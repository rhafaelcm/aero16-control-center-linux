//! Public GitHub release discovery and verified package downloads.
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
const API: &str = "https://api.github.com/repos/rhafaelcm/aero16-control-center-linux/releases";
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
    browser_download_url: String,
    size: u64,
}
#[derive(Debug, Deserialize)]
struct Release {
    tag_name: String,
    #[serde(default)]
    html_url: String,
    #[serde(default)]
    body: Option<String>,
    #[serde(default)]
    draft: bool,
    #[serde(default)]
    prerelease: bool,
    #[serde(default)]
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
fn fetch_release(url: &str) -> Result<Option<Release>> {
    let request = agent(15)
        .get(url)
        .header("User-Agent", &format!("{PACKAGE}/{}", crate::VERSION))
        .header("Accept", "application/vnd.github+json")
        .header("X-GitHub-Api-Version", "2022-11-28");
    match request.call() {
        Ok(mut response) => Ok(Some(
            response
                .body_mut()
                .with_config()
                .limit(1024 * 1024)
                .read_json()?,
        )),
        Err(ureq::Error::StatusCode(404)) => Ok(None),
        Err(ureq::Error::StatusCode(403 | 429)) => {
            bail!("O GitHub limitou temporariamente as consultas. Tente novamente mais tarde.")
        }
        Err(error) => Err(error).context("Não foi possível consultar os Releases do GitHub"),
    }
}
fn release_version(release: &Release) -> Result<Version> {
    let version = Version::parse(
        release
            .tag_name
            .strip_prefix('v')
            .context("Tag sem prefixo v")?,
    )?;
    ensure!(
        !release.draft && !release.prerelease && version.pre.is_empty() && version.build.is_empty(),
        "Release não estável"
    );
    Ok(version)
}
fn summarize(release: Option<Release>, format: Option<Format>) -> Result<Check> {
    let mut check = Check {
        latest: None,
        release_url: RELEASES_URL.into(),
        notes: String::new(),
        checked_at: now(),
        package_available: false,
        last_error: None,
    };
    if let Some(release) = release {
        let version = release_version(&release)?;
        check.package_available = format.is_some_and(|format| {
            release
                .assets
                .iter()
                .any(|a| a.name == format.asset_name(&version))
        }) && release.assets.iter().any(|a| a.name == "SHA256SUMS");
        check.latest = Some(version.to_string());
        check.notes = release.body.unwrap_or_default();
        let expected = format!("{RELEASES_URL}/tag/v{version}");
        check.release_url = if release.html_url == expected {
            release.html_url
        } else {
            expected
        };
    }
    Ok(check)
}
pub fn check() -> Result<Check> {
    summarize(
        fetch_release(&format!("{API}/latest"))?,
        Format::detect().ok(),
    )
}
/// Cache status for display; each application launch or manual check queries
/// fresh metadata before deciding whether to install an update.
pub fn check_and_cache() -> Result<Check> {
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
            });
            cached.checked_at = now();
            cached.last_error = Some(error.to_string());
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
        asset.browser_download_url
            == format!(
                "https://github.com/{REPOSITORY}/releases/download/v{version}/{}",
                asset.name
            ),
        "Origem do arquivo não corresponde ao repositório oficial"
    );
    Ok(&asset.browser_download_url)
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
    use std::os::unix::fs::{DirBuilderExt, MetadataExt, OpenOptionsExt};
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
    let install_lock = fs::OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .mode(0o600)
        .open(base.join("install.lock"))?;
    fs2::FileExt::try_lock_exclusive(&install_lock)
        .context("Outra atualização já está em andamento. Aguarde e tente novamente.")?;
    ensure!(
        version > installed_version(format)?,
        "A versão solicitada não é mais recente que a instalada"
    );
    let release =
        fetch_release(&format!("{API}/tags/v{version}"))?.context("Release não encontrada")?;
    ensure!(
        release_version(&release)? == version,
        "Tag não corresponde à versão solicitada"
    );
    let name = format.asset_name(&version);
    let package = release
        .assets
        .iter()
        .find(|a| a.name == name)
        .context("Pacote não disponível")?;
    let sums = release
        .assets
        .iter()
        .find(|a| a.name == "SHA256SUMS")
        .context("Manifesto de integridade ausente")?;
    ensure!(
        package.size > 0 && package.size <= MAX_PACKAGE && sums.size <= 65536,
        "Tamanho do arquivo inválido"
    );
    let stage = tempfile::tempdir_in(base)?;
    let file = stage.path().join(&name);
    let manifest = stage.path().join("SHA256SUMS");
    download(asset_url(sums, &version)?, &manifest, 65536)?;
    download(asset_url(package, &version)?, &file, MAX_PACKAGE)?;
    ensure!(
        fs::metadata(&file)?.len() == package.size,
        "Download incompleto"
    );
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
    #[test]
    fn semver_and_release_validation() {
        let current = Version::parse(crate::VERSION).unwrap();
        let version = Version::new(current.major, current.minor + 1, 0);
        let release = Release {
            tag_name: format!("v{version}"),
            html_url: "https://example.org".into(),
            body: None,
            draft: false,
            prerelease: false,
            assets: vec![
                Asset {
                    name: Format::Deb.asset_name(&version),
                    browser_download_url: String::new(),
                    size: 1,
                },
                Asset {
                    name: "SHA256SUMS".into(),
                    browser_download_url: String::new(),
                    size: 1,
                },
            ],
        };
        let result = summarize(Some(release), Some(Format::Deb)).unwrap();
        assert!(result.available());
        assert!(result.release_url.starts_with(RELEASES_URL));
        assert!(!summarize(None, Some(Format::Deb)).unwrap().available());
        assert!(Version::parse("1.10.0").unwrap() > Version::parse("1.9.0").unwrap());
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
            browser_download_url: "https://evil.invalid/package.deb".into(),
            size: 1,
        };
        assert!(asset_url(&asset, &Version::new(1, 0, 0)).is_err());
    }
}
