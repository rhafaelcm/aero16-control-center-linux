//! Static release manifests and verified package downloads; no GitHub REST API.
use anyhow::{bail, ensure, Context, Result};
use semver::Version;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    fs,
    io::{Read, Write},
    path::{Path, PathBuf},
    process::Command,
    time::{Duration, SystemTime, UNIX_EPOCH},
};

pub const PACKAGE: &str = "aero16-control-center-linux";
pub const REPOSITORY: &str = "rhafaelcm/aero16-control-center-linux";
pub const RELEASES_URL: &str = "https://github.com/rhafaelcm/aero16-control-center-linux/releases";
pub const HELPER: &str = "/usr/libexec/aero16-control-center-linux/update-helper";
pub const MANIFEST_URL: &str =
    "https://github.com/rhafaelcm/aero16-control-center-linux/releases/latest/download/update.json";
const MAX_PACKAGE: u64 = 256 * 1024 * 1024;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Format {
    Deb,
    Rpm,
}
impl Format {
    pub fn detect() -> Result<Self> {
        ensure!(
            std::env::consts::ARCH == "x86_64",
            "Atualização disponível apenas para x86_64."
        );
        Self::from_os_release(&fs::read_to_string("/etc/os-release")?)
    }
    pub fn from_os_release(text: &str) -> Result<Self> {
        let field = |name: &str| {
            text.lines()
                .find_map(|line| line.strip_prefix(&format!("{name}=")))
                .unwrap_or("")
                .trim_matches('"')
        };
        let id = field("ID");
        let major = field("VERSION_ID")
            .split('.')
            .next()
            .unwrap_or("")
            .parse::<u32>()
            .unwrap_or(0);
        match id {
            "ubuntu" if major >= 24 => Ok(Self::Deb),
            "debian" if major >= 13 => Ok(Self::Deb),
            "fedora" if major >= 44 => Ok(Self::Rpm),
            _ => bail!(
                "Atualização integrada: Ubuntu 24.04+, Debian 13+ ou Fedora 44+ são necessários."
            ),
        }
    }
    pub fn asset_name(self, version: &Version) -> String {
        match self {
            Self::Deb => format!("{PACKAGE}_{version}_amd64.deb"),
            Self::Rpm => format!("{PACKAGE}-{version}-1.x86_64.rpm"),
        }
    }
}

#[derive(Debug, Deserialize)]
struct Asset {
    name: String,
    url: String,
    size: u64,
    sha256: String,
}
#[derive(Debug, Deserialize)]
struct Manifest {
    schema_version: u32,
    version: String,
    notes: String,
    assets: Vec<Asset>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Check {
    pub latest: Option<String>,
    pub release_url: String,
    pub notes: String,
    pub checked_at: u64,
    pub package_available: bool,
    #[serde(default)]
    pub last_error: Option<String>,
    #[serde(default)]
    pub retry_at: u64,
}
impl Check {
    pub fn available(&self) -> bool {
        self.last_error.is_none()
            && self.package_available
            && self
                .latest
                .as_deref()
                .and_then(|s| Version::parse(s).ok())
                .is_some_and(|version| {
                    version > Version::parse(crate::VERSION).expect("Cargo version")
                })
    }
}

pub fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs()
}
fn agent(seconds: u64) -> ureq::Agent {
    ureq::Agent::config_builder()
        .timeout_global(Some(Duration::from_secs(seconds)))
        .https_only(true)
        .build()
        .into()
}
#[derive(Debug)]
struct RetryLater(u64);
impl std::fmt::Display for RetryLater {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "O servidor pediu uma pausa. Tente novamente em {} segundos.",
            self.0.saturating_sub(now())
        )
    }
}
impl std::error::Error for RetryLater {}

fn retry_time(retry_after: Option<&str>, reset: Option<&str>, current: u64) -> u64 {
    let delay = retry_after
        .and_then(|s| s.parse::<u64>().ok())
        .unwrap_or(60)
        .max(1);
    current
        .saturating_add(delay)
        .max(reset.and_then(|s| s.parse().ok()).unwrap_or(0))
}

fn fetch_manifest(url: &str) -> Result<Option<Manifest>> {
    let mut response = agent(15)
        .get(url)
        .header("User-Agent", &format!("{PACKAGE}/{}", crate::VERSION))
        .header("Accept", "application/json")
        .header("Cache-Control", "no-cache")
        .config()
        .http_status_as_error(false)
        .build()
        .call()
        .context("Não foi possível consultar o manifesto de atualização")?;
    match response.status().as_u16() {
        200 => Ok(Some(
            response
                .body_mut()
                .with_config()
                .limit(1024 * 1024)
                .read_json()?,
        )),
        404 => Ok(None),
        403 | 429 | 503 => {
            let header = |name: &str| response.headers().get(name).and_then(|v| v.to_str().ok());
            Err(RetryLater(retry_time(
                header("retry-after"),
                header("x-ratelimit-reset"),
                now(),
            ))
            .into())
        }
        status => bail!("Não foi possível consultar o manifesto de atualização (HTTP {status})"),
    }
}
fn manifest_url(version: &Version) -> String {
    format!("{RELEASES_URL}/download/v{version}/update.json")
}

fn valid_hash(hash: &str) -> bool {
    hash.len() == 64 && hash.bytes().all(|b| b.is_ascii_hexdigit())
}

fn manifest_version(manifest: &Manifest) -> Result<Version> {
    ensure!(
        manifest.schema_version == 1,
        "Formato de manifesto não suportado"
    );
    let version = Version::parse(&manifest.version)?;
    ensure!(
        version.pre.is_empty()
            && version.build.is_empty()
            && version.to_string() == manifest.version,
        "Versão de atualização inválida ou não estável"
    );
    let names = [
        Format::Deb.asset_name(&version),
        Format::Rpm.asset_name(&version),
        "SHA256SUMS".into(),
    ];
    ensure!(
        manifest.assets.len() == names.len(),
        "Lista de arquivos do manifesto inválida"
    );
    for name in names {
        let asset = manifest_asset(manifest, &name)?;
        let limit = if name == "SHA256SUMS" {
            65536
        } else {
            MAX_PACKAGE
        };
        ensure!(
            asset.size > 0 && asset.size <= limit && valid_hash(&asset.sha256),
            "Tamanho ou SHA256 inválido no manifesto"
        );
        asset_url(asset, &version)?;
    }
    Ok(version)
}

fn manifest_asset<'a>(manifest: &'a Manifest, name: &str) -> Result<&'a Asset> {
    let mut assets = manifest.assets.iter().filter(|a| a.name == name);
    let asset = assets.next().context("Arquivo ausente no manifesto")?;
    ensure!(assets.next().is_none(), "Arquivo duplicado no manifesto");
    Ok(asset)
}

fn summarize(manifest: Option<Manifest>, format: Option<Format>) -> Result<Check> {
    let mut check = Check {
        latest: None,
        release_url: RELEASES_URL.into(),
        notes: String::new(),
        checked_at: now(),
        package_available: false,
        last_error: None,
        retry_at: 0,
    };
    if let Some(manifest) = manifest {
        let version = manifest_version(&manifest)?;
        check.package_available = format.is_some();
        check.latest = Some(version.to_string());
        check.notes = manifest.notes;
        check.release_url = format!("{RELEASES_URL}/tag/v{version}");
    }
    Ok(check)
}
pub fn check() -> Result<Check> {
    summarize(fetch_manifest(MANIFEST_URL)?, Format::detect().ok())
}
fn retry_pending(check: &Check, current: u64) -> bool {
    check.retry_at > current
}

/// Always fetch fresh metadata unless a previous failure requires a pause.
pub fn check_and_cache() -> Result<Check> {
    if let Some(check) = load_cache().filter(|c| retry_pending(c, now())) {
        return Err(RetryLater(check.retry_at).into());
    }
    match check() {
        Ok(check) => {
            let _ = save_cache(&check);
            Ok(check)
        }
        Err(error) => {
            let mut cached = load_cache().unwrap_or(Check {
                latest: None,
                release_url: RELEASES_URL.into(),
                notes: String::new(),
                checked_at: now(),
                package_available: false,
                last_error: None,
                retry_at: 0,
            });
            cached.checked_at = now();
            cached.last_error = Some(error.to_string());
            cached.retry_at = error
                .downcast_ref::<RetryLater>()
                .map_or_else(|| now().saturating_add(60), |e| e.0);
            let _ = save_cache(&cached);
            Err(error)
        }
    }
}
pub fn cache_directory() -> Option<PathBuf> {
    std::env::var_os("XDG_CACHE_HOME")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".cache")))
        .map(|base| base.join(PACKAGE))
}
fn cache_path() -> Option<PathBuf> {
    cache_directory().map(|base| base.join("updates.json"))
}
pub fn load_cache() -> Option<Check> {
    serde_json::from_slice(&fs::read(cache_path()?).ok()?).ok()
}
pub fn save_cache(check: &Check) -> Result<()> {
    if let Some(path) = cache_path() {
        let parent = path.parent().expect("cache parent");
        fs::create_dir_all(parent)?;
        let mut temp = tempfile::NamedTempFile::new_in(parent)?;
        serde_json::to_writer(&mut temp, check)?;
        temp.persist(path)?;
    }
    Ok(())
}
fn asset_url<'a>(asset: &'a Asset, version: &Version) -> Result<&'a str> {
    ensure!(
        asset.url
            == format!(
                "https://github.com/{REPOSITORY}/releases/download/v{version}/{}",
                asset.name
            ),
        "Origem do arquivo não corresponde ao repositório oficial"
    );
    Ok(&asset.url)
}
fn download(url: &str, dest: &Path, limit: u64) -> Result<()> {
    let mut response = agent(180).get(url).header("User-Agent", PACKAGE).call()?;
    let mut input = response.body_mut().as_reader().take(limit + 1);
    let mut output = fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(dest)?;
    let copied = std::io::copy(&mut input, &mut output)?;
    ensure!(copied <= limit, "Arquivo excedeu o limite esperado");
    output.flush()?;
    Ok(())
}

fn download_asset(asset: &Asset, version: &Version, dest: &Path, limit: u64) -> Result<()> {
    download(asset_url(asset, version)?, dest, limit)?;
    ensure!(
        fs::metadata(dest)?.len() == asset.size,
        "Download incompleto"
    );
    verify_checksum(
        dest,
        &format!("{}  {}\n", asset.sha256, asset.name),
        &asset.name,
    )
}
pub fn verify_checksum(file: &Path, manifest: &str, name: &str) -> Result<()> {
    let mut matches = manifest.lines().filter_map(|line| {
        let (hash, path) = line.split_once(char::is_whitespace)?;
        (path.trim_start().trim_start_matches('*') == name).then_some(hash)
    });
    let expected = matches.next().context("Checksum do pacote ausente")?;
    ensure!(
        matches.next().is_none()
            && expected.len() == 64
            && expected.bytes().all(|b| b.is_ascii_hexdigit()),
        "Manifesto SHA256 inválido"
    );
    let mut input = fs::File::open(file)?;
    let mut hash = Sha256::new();
    let mut buffer = [0u8; 65536];
    loop {
        let count = input.read(&mut buffer)?;
        if count == 0 {
            break;
        }
        hash.update(&buffer[..count]);
    }
    ensure!(
        format!("{:x}", hash.finalize()) == expected.to_ascii_lowercase(),
        "Checksum SHA256 não confere; instalação cancelada"
    );
    Ok(())
}
fn output(command: &mut Command) -> Result<String> {
    let result = command.output()?;
    ensure!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    Ok(String::from_utf8(result.stdout)?.trim().to_owned())
}
fn installed_version(format: Format) -> Result<Version> {
    let text = match format {
        Format::Deb => {
            output(Command::new("/usr/bin/dpkg-query").args(["-W", "-f=${Version}", PACKAGE]))?
        }
        Format::Rpm => {
            output(Command::new("/usr/bin/rpm").args(["-q", "--qf", "%{VERSION}", PACKAGE]))?
        }
    };
    Ok(Version::parse(&text)?)
}
fn verify_metadata(file: &Path, format: Format, version: &Version) -> Result<()> {
    let text = match format {
        Format::Deb => output(Command::new("/usr/bin/dpkg-deb").arg("-f").arg(file).args([
            "Package",
            "Version",
            "Architecture",
        ]))?,
        Format::Rpm => output(
            Command::new("/usr/bin/rpm")
                .args(["-qp", "--qf", "%{NAME}\\n%{VERSION}\\n%{ARCH}"])
                .arg(file),
        )?,
    };
    let expected_arch = if format == Format::Deb {
        "amd64"
    } else {
        "x86_64"
    };
    // dpkg-deb prefixes field names when multiple fields are requested.
    let fields: Vec<_> = text
        .lines()
        .map(|line| line.split_once(": ").map_or(line, |(_, value)| value))
        .collect();
    ensure!(
        fields == [PACKAGE, &version.to_string(), expected_arch],
        "Identidade, versão ou arquitetura do pacote incorreta"
    );
    Ok(())
}

fn installer_command(version: &str, privileged: bool) -> Command {
    let mut command = if privileged {
        Command::new(HELPER)
    } else {
        let mut command = Command::new("/usr/bin/pkexec");
        command.arg(HELPER);
        command
    };
    command.args(["--target-version", version]);
    command
}

/// Both desktop and terminal use the same privileged helper and install lock.
pub fn installation_command(version: &str) -> Command {
    installer_command(version, unsafe { libc::geteuid() } == 0)
}

fn update_with(check: Check, installer: impl FnOnce(&str) -> Result<()>) -> Result<Option<String>> {
    ensure!(
        check.last_error.is_none(),
        "A consulta de atualização falhou"
    );
    if !check.available() {
        ensure!(
            check.package_available,
            "Não há pacote de atualização compatível disponível"
        );
        return Ok(None);
    }
    let version = check.latest.context("Versão de atualização ausente")?;
    installer(&version)?;
    Ok(Some(version))
}

/// Explicit terminal update request: a check alone never calls this function.
pub fn update() -> Result<Option<String>> {
    update_with(check_and_cache()?, |version| {
        ensure!(
            Path::new(HELPER).is_file(),
            "Instale o pacote DEB ou RPM para habilitar as atualizações"
        );
        let status = installation_command(version).status()?;
        ensure!(
            status.success(),
            "A atualização foi cancelada ou falhou ({status})"
        );
        Ok(())
    })
}

fn acquire_install_lock(path: &Path) -> Result<fs::File> {
    use std::os::unix::fs::OpenOptionsExt;
    let lock = fs::OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .mode(0o600)
        .open(path)?;
    fs2::FileExt::try_lock_exclusive(&lock)
        .context("Outra atualização já está em andamento. Aguarde e tente novamente.")?;
    Ok(lock)
}
/// Privileged entrypoint. The caller can choose only a newer stable version;
/// URLs, staging paths and package-manager commands are not caller-controlled.
pub fn install(version_text: &str) -> Result<()> {
    ensure!(
        unsafe { libc::geteuid() } == 0,
        "A instalação requer autenticação administrativa"
    );
    let version = Version::parse(version_text)?;
    ensure!(
        version.pre.is_empty() && version.build.is_empty(),
        "Apenas versões estáveis são aceitas"
    );
    let format = Format::detect()?;
    use std::os::unix::fs::{DirBuilderExt, MetadataExt};
    let base = Path::new("/var/cache/aero16-control-center-linux");
    fs::DirBuilder::new()
        .mode(0o700)
        .create(base)
        .or_else(|e| {
            if e.kind() == std::io::ErrorKind::AlreadyExists {
                Ok(())
            } else {
                Err(e)
            }
        })?;
    let metadata = fs::symlink_metadata(base)?;
    ensure!(
        metadata.is_dir() && metadata.uid() == 0 && metadata.mode() & 0o022 == 0,
        "Diretório de atualização inseguro"
    );
    let _install_lock = acquire_install_lock(&base.join("install.lock"))?;
    ensure!(
        version > installed_version(format)?,
        "A versão solicitada não é mais recente que a instalada"
    );
    // Pin metadata to the requested release, even if latest changes while the
    // user is authenticating. Never accept URLs or hashes from the GUI cache.
    let release =
        fetch_manifest(&manifest_url(&version))?.context("Manifesto da versão não encontrado")?;
    ensure!(
        manifest_version(&release)? == version,
        "Manifesto não corresponde à versão solicitada"
    );
    let name = format.asset_name(&version);
    let package = manifest_asset(&release, &name)?;
    let sums = manifest_asset(&release, "SHA256SUMS")?;
    let stage = tempfile::tempdir_in(base)?;
    let file = stage.path().join(&name);
    let manifest = stage.path().join("SHA256SUMS");
    download_asset(sums, &version, &manifest, 65536)?;
    download_asset(package, &version, &file, MAX_PACKAGE)?;
    verify_checksum(&file, &fs::read_to_string(&manifest)?, &name)?;
    verify_metadata(&file, format, &version)?;
    let status = match format {
        Format::Deb => Command::new("/usr/bin/apt-get")
            .args(["install", "--yes"])
            .arg(&file)
            .status()?,
        Format::Rpm => Command::new("/usr/bin/dnf")
            .args(["install", "--assumeyes"])
            .arg(&file)
            .status()?,
    };
    ensure!(
        status.success(),
        "O gerenciador de pacotes não concluiu a instalação"
    );
    ensure!(
        installed_version(format)? == version,
        "Não foi possível confirmar a versão instalada"
    );
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn distro_selection_and_names() {
        assert_eq!(
            Format::from_os_release("ID=ubuntu\nVERSION_ID=\"24.04\"").unwrap(),
            Format::Deb
        );
        assert_eq!(
            Format::from_os_release("ID=fedora\nVERSION_ID=44").unwrap(),
            Format::Rpm
        );
        assert!(Format::from_os_release("ID=ubuntu\nVERSION_ID=22.04").is_err());
        assert!(Format::from_os_release("ID=fedora\nVERSION_ID=43").is_err());
        assert_eq!(
            Format::Deb.asset_name(&Version::new(1, 0, 0)),
            "aero16-control-center-linux_1.0.0_amd64.deb"
        );
    }
    fn manifest_fixture(version: &Version) -> Manifest {
        Manifest {
            schema_version: 1,
            version: version.to_string(),
            notes: "Notas da versão".into(),
            assets: [
                Format::Deb.asset_name(version),
                Format::Rpm.asset_name(version),
                "SHA256SUMS".into(),
            ]
            .into_iter()
            .map(|name| Asset {
                url: format!("{RELEASES_URL}/download/v{version}/{name}"),
                name,
                size: 1,
                sha256: "0".repeat(64),
            })
            .collect(),
        }
    }

    #[test]
    fn semver_and_static_manifest_validation() {
        let current = Version::parse(crate::VERSION).unwrap();
        let version = Version::new(current.major, current.minor + 1, 0);
        let result = summarize(Some(manifest_fixture(&version)), Some(Format::Deb)).unwrap();
        assert!(result.available());
        assert_eq!(result.release_url, format!("{RELEASES_URL}/tag/v{version}"));
        assert_eq!(result.notes, "Notas da versão");
        assert_eq!(
            manifest_url(&version),
            format!("{RELEASES_URL}/download/v{version}/update.json")
        );
        assert!(!summarize(None, Some(Format::Deb)).unwrap().available());
        assert!(!summarize(Some(manifest_fixture(&version)), None)
            .unwrap()
            .available());
        assert!(Version::parse("1.10.0").unwrap() > Version::parse("1.9.0").unwrap());
    }

    #[test]
    fn reject_unsafe_incomplete_or_inconsistent_update_manifests() {
        let version = Version::new(1, 2, 1);
        for invalid in ["1.2.1-beta.1", "1.2.1+local", "v1.2.1", "../1.2.1"] {
            let mut manifest = manifest_fixture(&version);
            manifest.version = invalid.into();
            assert!(manifest_version(&manifest).is_err());
        }
        let mut manifest = manifest_fixture(&version);
        manifest.schema_version = 2;
        assert!(manifest_version(&manifest).is_err());
        let mut manifest = manifest_fixture(&version);
        manifest.assets.pop();
        assert!(manifest_version(&manifest).is_err());
        let mut manifest = manifest_fixture(&version);
        manifest.assets[0].name = manifest.assets[1].name.clone();
        assert!(manifest_version(&manifest).is_err());
        for url in ["https://evil.invalid/package.deb", "http://github.com/package.deb", "https://github.com/rhafaelcm/aero16-control-center-linux/releases/latest/download/package.deb"] {
            let mut manifest = manifest_fixture(&version);
            manifest.assets[0].url = url.into();
            assert!(manifest_version(&manifest).is_err());
        }
        for size in [0, MAX_PACKAGE + 1] {
            let mut manifest = manifest_fixture(&version);
            manifest.assets[0].size = size;
            assert!(manifest_version(&manifest).is_err());
        }
        let mut manifest = manifest_fixture(&version);
        manifest.assets[2].size = 65537;
        assert!(manifest_version(&manifest).is_err());
        let mut manifest = manifest_fixture(&version);
        manifest.assets[0].sha256 = "z".repeat(64);
        assert!(manifest_version(&manifest).is_err());
    }

    #[test]
    fn fresh_checks_are_not_delayed_but_failure_pauses_are_preserved() {
        let mut check = summarize(None, None).unwrap();
        check.checked_at = 1000;
        assert!(!retry_pending(&check, 1000));
        assert!(!retry_pending(&check, 1001));
        check.last_error = Some("temporarily unavailable".into());
        check.retry_at = 2000;
        assert!(retry_pending(&check, 1999));
        assert!(!retry_pending(&check, 2000));
        assert_eq!(retry_time(Some("120"), None, 1000), 1120);
        assert_eq!(retry_time(Some("120"), Some("1300"), 1000), 1300);
        assert_eq!(retry_time(None, None, 1000), 1060);
    }

    #[test]
    fn terminal_updates_only_install_new_versions_and_propagate_cancellation() {
        let current = Version::parse(crate::VERSION).unwrap();
        let check = summarize(Some(manifest_fixture(&current)), Some(Format::Deb)).unwrap();
        assert!(
            update_with(check, |_| panic!("current version must not install"))
                .unwrap()
                .is_none()
        );
        let next = Version::new(current.major, current.minor + 1, 0);
        let check = summarize(Some(manifest_fixture(&next)), Some(Format::Deb)).unwrap();
        let mut requests = Vec::new();
        assert_eq!(
            update_with(check, |version| {
                requests.push(version.to_owned());
                Ok(())
            })
            .unwrap(),
            Some(next.to_string())
        );
        assert_eq!(requests, vec![next.to_string()]);
        let check = summarize(Some(manifest_fixture(&next)), Some(Format::Deb)).unwrap();
        let mut attempts = 0;
        assert!(update_with(check, |_| {
            attempts += 1;
            anyhow::bail!("cancelled")
        })
        .is_err());
        assert_eq!(attempts, 1);
    }

    #[test]
    fn terminal_and_desktop_use_one_helper_with_optional_authentication() {
        let regular = installer_command("1.2.2", false);
        assert_eq!(regular.get_program(), "/usr/bin/pkexec");
        assert_eq!(
            regular.get_args().collect::<Vec<_>>(),
            [HELPER, "--target-version", "1.2.2"]
        );
        let root = installer_command("1.2.2", true);
        assert_eq!(root.get_program(), HELPER);
        assert_eq!(
            root.get_args().collect::<Vec<_>>(),
            ["--target-version", "1.2.2"]
        );
    }

    #[test]
    fn the_shared_installation_lock_excludes_concurrent_requests() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("install.lock");
        let first = acquire_install_lock(&path).unwrap();
        assert!(acquire_install_lock(&path).is_err());
        drop(first);
        assert!(acquire_install_lock(&path).is_ok());
    }

    #[test]
    fn reject_corrupt_or_missing_checksums_and_untrusted_urls() {
        let file = tempfile::NamedTempFile::new().unwrap();
        fs::write(file.path(), b"abc").unwrap();
        let digest = format!("{:x}", Sha256::digest(b"abc"));
        verify_checksum(
            file.path(),
            &format!("{digest}  package.deb\n"),
            "package.deb",
        )
        .unwrap();
        assert!(verify_checksum(
            file.path(),
            &format!("{}  package.deb", "0".repeat(64)),
            "package.deb"
        )
        .is_err());
        assert!(
            verify_checksum(file.path(), &format!("{digest}  other.deb"), "package.deb").is_err()
        );
        let asset = Asset {
            name: "package.deb".into(),
            url: "https://evil.invalid/package.deb".into(),
            size: 1,
            sha256: digest,
        };
        assert!(asset_url(&asset, &Version::new(1, 0, 0)).is_err());
    }
}
