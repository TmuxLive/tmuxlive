//! Auto-update assinado do TmuxLive.
//!
//! Fluxo de uma atualização:
//! 1. consulta a última release em `github.com/TmuxLive/tmuxlive`;
//! 2. só prossegue se a versão for **maior** que a atual (sem downgrade);
//! 3. baixa `SHA256SUMS` e `SHA256SUMS.sig` e verifica a assinatura Ed25519
//!    com a chave pública embutida no binário (`keys/release-signing.pub`);
//! 4. baixa o pacote da plataforma e confere o SHA-256 contra o manifesto;
//! 5. extrai o binário e substitui o executável em uso.
//!
//! Quando o programa foi instalado por um gerenciador de pacotes (apt, dnf,
//! pacman, Flatpak, Homebrew), ele **não** se substitui: o gerenciador é dono
//! do arquivo. Nesse caso só informa a versão nova e o comando de atualização.

use std::{
    collections::HashMap,
    io::Read,
    path::{Path, PathBuf},
    time::Duration,
};

use anyhow::{Context, Result, anyhow, bail, ensure};
use base64::Engine;
use ed25519_dalek::{Signature, Verifier, VerifyingKey};
use semver::Version;
use serde::Deserialize;
use sha2::{Digest, Sha256};

/// Repositório de onde vêm as releases.
pub const REPO: &str = "TmuxLive/tmuxlive";
/// ID do app no Flatpak.
pub const FLATPAK_ID: &str = "io.github.TmuxLive.tmuxlive";
/// Alvo (target triple) para o qual este binário foi compilado.
pub const TARGET: &str = env!("TMUXLIVE_TARGET");

const PUBLIC_KEY: &str = include_str!("../../../keys/release-signing.pub");
const MANIFEST: &str = "SHA256SUMS";
const MAX_DOWNLOAD: u64 = 128 * 1024 * 1024;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Program {
    Client,
    Server,
}

impl Program {
    pub fn binary(self) -> &'static str {
        match self {
            Program::Client => "tmuxlive",
            Program::Server => "tmuxlive-server",
        }
    }

    fn exe_name(self) -> String {
        format!("{}{}", self.binary(), std::env::consts::EXE_SUFFIX)
    }
}

/// Como o programa foi instalado (decide se ele pode se substituir sozinho).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum InstallMethod {
    Deb,
    Rpm,
    Arch,
    Flatpak,
    Homebrew,
    /// Pacote .tar.gz, instalador MSI (por usuário) ou compilado à mão.
    Standalone,
}

impl InstallMethod {
    pub fn detect(program: Program) -> Self {
        let exe = std::env::current_exe()
            .and_then(|p| p.canonicalize())
            .unwrap_or_default();
        let in_flatpak = std::env::var_os("FLATPAK_ID").is_some() || Path::new("/.flatpak-info").exists();
        detect_from(&exe, in_flatpak, program, &|p: &Path| p.exists())
    }

    pub fn self_updates(self) -> bool {
        self == InstallMethod::Standalone
    }

    pub fn label(self) -> &'static str {
        match self {
            InstallMethod::Deb => "pacote .deb (apt)",
            InstallMethod::Rpm => "pacote .rpm (dnf/zypper)",
            InstallMethod::Arch => "pacote do Arch (pacman/AUR)",
            InstallMethod::Flatpak => "Flatpak",
            InstallMethod::Homebrew => "Homebrew",
            InstallMethod::Standalone => "binário independente",
        }
    }

    /// Comando que o usuário deve rodar para atualizar.
    pub fn hint(self, program: Program) -> String {
        let pkg = program.binary();
        match self {
            InstallMethod::Deb => format!("sudo apt update && sudo apt install --only-upgrade {pkg}"),
            InstallMethod::Rpm => format!("sudo dnf upgrade {pkg}"),
            InstallMethod::Arch => format!("yay -Syu {pkg}-bin"),
            InstallMethod::Flatpak => format!("flatpak update {FLATPAK_ID}"),
            InstallMethod::Homebrew => format!("brew upgrade {pkg}"),
            InstallMethod::Standalone => match program {
                Program::Client => "reabra o TmuxLive".to_string(),
                Program::Server => format!("{pkg} update"),
            },
        }
    }
}

fn detect_from(exe: &Path, in_flatpak: bool, program: Program, exists: &dyn Fn(&Path) -> bool) -> InstallMethod {
    if in_flatpak || exe.starts_with("/app/") {
        return InstallMethod::Flatpak;
    }
    let s = exe.to_string_lossy();
    if s.contains("/Cellar/") || s.contains("/homebrew/") || s.contains("/linuxbrew/") {
        return InstallMethod::Homebrew;
    }
    if exe.starts_with("/usr/") && !exe.starts_with("/usr/local/") {
        let pkg = program.binary();
        if exists(&PathBuf::from(format!("/var/lib/dpkg/info/{pkg}.list"))) {
            return InstallMethod::Deb;
        }
        if exists(Path::new("/var/lib/pacman/local")) {
            return InstallMethod::Arch;
        }
        if exists(Path::new("/var/lib/rpm")) || exists(Path::new("/usr/lib/sysimage/rpm")) {
            return InstallMethod::Rpm;
        }
        if exists(Path::new("/var/lib/dpkg")) {
            return InstallMethod::Deb;
        }
    }
    InstallMethod::Standalone
}

/// Alvo usado nos nomes dos pacotes publicados para `program`. No Linux, o
/// servidor é musl estático e o app gráfico usa glibc (precisa carregar as
/// bibliotecas de Wayland/X11/OpenGL do sistema).
pub fn release_target(program: Program) -> String {
    release_target_for(TARGET, program)
}

fn release_target_for(target: &str, program: Program) -> String {
    match program {
        Program::Server => target.replace("-linux-gnu", "-linux-musl"),
        Program::Client => target.replace("-linux-musl", "-linux-gnu"),
    }
}

/// Nome do pacote de uma versão para este alvo.
pub fn archive_name(tag: &str, program: Program) -> String {
    format!("tmuxlive-{tag}-{}.tar.gz", release_target(program))
}

// ---------------- Verificação ----------------

fn public_key() -> Result<VerifyingKey> {
    let raw = base64::engine::general_purpose::STANDARD
        .decode(PUBLIC_KEY.trim())
        .map_err(|_| anyhow!("este build não tem chave de assinatura configurada; auto-update desativado"))?;
    let bytes: [u8; 32] = raw
        .try_into()
        .map_err(|_| anyhow!("chave pública de atualização inválida"))?;
    VerifyingKey::from_bytes(&bytes).map_err(|_| anyhow!("chave pública de atualização inválida"))
}

/// Verifica a assinatura (base64 de 64 bytes Ed25519) do manifesto.
fn verify_manifest(key: &VerifyingKey, manifest: &[u8], sig_b64: &str) -> Result<()> {
    let raw = base64::engine::general_purpose::STANDARD
        .decode(sig_b64.trim())
        .context("assinatura do manifesto mal formada")?;
    let bytes: [u8; 64] = raw
        .try_into()
        .map_err(|_| anyhow!("assinatura do manifesto com tamanho inválido"))?;
    key.verify(manifest, &Signature::from_bytes(&bytes))
        .map_err(|_| anyhow!("ASSINATURA INVÁLIDA no manifesto da release — atualização recusada"))
}

/// Lê um manifesto no formato do `sha256sum` (`<hash>  <arquivo>`).
fn parse_manifest(text: &str) -> HashMap<String, String> {
    text.lines()
        .filter_map(|l| {
            let (hash, name) = l.trim().split_once(char::is_whitespace)?;
            let name = name.trim_start().trim_start_matches('*');
            (hash.len() == 64 && hash.chars().all(|c| c.is_ascii_hexdigit()))
                .then(|| (name.to_string(), hash.to_ascii_lowercase()))
        })
        .collect()
}

fn sha256_hex(data: &[u8]) -> String {
    Sha256::digest(data).iter().map(|b| format!("{b:02x}")).collect()
}

/// Extrai `bin` de um .tar.gz (procura pelo nome do arquivo em qualquer pasta).
fn extract_binary(targz: &[u8], bin: &str) -> Result<Vec<u8>> {
    let mut archive = tar::Archive::new(flate2::read::GzDecoder::new(targz));
    for entry in archive.entries()? {
        let mut entry = entry?;
        if entry.header().entry_type().is_file() && entry.path()?.file_name().is_some_and(|n| n == bin) {
            let mut out = Vec::new();
            entry.read_to_end(&mut out)?;
            ensure!(!out.is_empty(), "binário vazio no pacote");
            return Ok(out);
        }
    }
    bail!("o pacote não contém {bin}")
}

// ---------------- Releases ----------------

#[derive(Debug, Clone, Deserialize)]
struct Asset {
    name: String,
    browser_download_url: String,
    size: u64,
}

#[derive(Debug, Deserialize)]
struct GhRelease {
    tag_name: String,
    #[serde(default)]
    draft: bool,
    #[serde(default)]
    prerelease: bool,
    assets: Vec<Asset>,
}

#[derive(Debug, Clone)]
pub struct Release {
    pub version: Version,
    pub tag: String,
    assets: Vec<Asset>,
}

impl Release {
    fn asset(&self, name: &str) -> Result<&Asset> {
        self.assets
            .iter()
            .find(|a| a.name == name)
            .ok_or_else(|| anyhow!("a release {} não tem o arquivo {name}", self.tag))
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Outcome {
    UpToDate(Version),
    /// O executável em disco foi substituído; vale na próxima execução.
    Updated {
        from: Version,
        to: Version,
    },
    /// Há versão nova, mas a instalação é gerenciada por outro programa.
    Available {
        version: Version,
        method: InstallMethod,
        hint: String,
    },
}

pub struct Updater {
    http: reqwest::Client,
    program: Program,
    current: Version,
}

impl Updater {
    pub fn new(program: Program, current_version: &str) -> Result<Self> {
        let http = reqwest::Client::builder()
            .user_agent(concat!("tmuxlive-updater/", env!("CARGO_PKG_VERSION")))
            .connect_timeout(Duration::from_secs(15))
            .timeout(Duration::from_secs(300))
            .build()?;
        Ok(Self {
            http,
            program,
            current: Version::parse(current_version)?,
        })
    }

    pub fn current(&self) -> &Version {
        &self.current
    }

    /// Última release publicada (ignora rascunhos e pré-lançamentos).
    pub async fn latest(&self) -> Result<Release> {
        let url = format!("https://api.github.com/repos/{REPO}/releases/latest");
        let res = self
            .http
            .get(url)
            .header("Accept", "application/vnd.github+json")
            .send()
            .await
            .context("sem conexão com o GitHub")?;
        if res.status() == reqwest::StatusCode::NOT_FOUND {
            bail!("nenhuma versão publicada ainda em github.com/{REPO}/releases");
        }
        let rel: GhRelease = res
            .error_for_status()
            .context("o GitHub recusou a consulta de versões")?
            .json()
            .await?;
        ensure!(!rel.draft && !rel.prerelease, "a última release não é estável");
        let version = Version::parse(rel.tag_name.trim_start_matches('v'))
            .with_context(|| format!("tag de versão inválida: {}", rel.tag_name))?;
        Ok(Release {
            version,
            tag: rel.tag_name,
            assets: rel.assets,
        })
    }

    async fn download(&self, asset: &Asset) -> Result<Vec<u8>> {
        ensure!(asset.size <= MAX_DOWNLOAD, "arquivo {} grande demais", asset.name);
        let res = self
            .http
            .get(&asset.browser_download_url)
            .send()
            .await?
            .error_for_status()?;
        if res.content_length().is_some_and(|l| l > MAX_DOWNLOAD) {
            bail!("arquivo {} grande demais", asset.name);
        }
        let bytes = res.bytes().await?;
        ensure!(
            bytes.len() as u64 <= MAX_DOWNLOAD,
            "arquivo {} grande demais",
            asset.name
        );
        Ok(bytes.to_vec())
    }

    /// Baixa, verifica e instala a release no lugar do executável atual.
    pub async fn apply(&self, rel: &Release) -> Result<()> {
        ensure!(rel.version > self.current, "a versão {} não é mais nova", rel.version);
        let key = public_key()?;

        let manifest = self.download(rel.asset(MANIFEST)?).await?;
        let sig = self.download(rel.asset(&format!("{MANIFEST}.sig"))?).await?;
        verify_manifest(&key, &manifest, &String::from_utf8_lossy(&sig))?;
        let sums = parse_manifest(&String::from_utf8_lossy(&manifest));

        let name = archive_name(&rel.tag, self.program);
        let expected = sums
            .get(&name)
            .ok_or_else(|| anyhow!("o manifesto assinado não lista {name}"))?;
        let archive = self.download(rel.asset(&name)?).await?;
        ensure!(
            &sha256_hex(&archive) == expected,
            "SHA-256 de {name} não confere com o manifesto assinado — atualização recusada"
        );

        let binary = extract_binary(&archive, &self.program.exe_name())?;
        install(&binary)
    }

    /// Verifica e, se a instalação permitir, aplica a atualização.
    pub async fn run(&self) -> Result<Outcome> {
        let rel = self.latest().await?;
        if rel.version <= self.current {
            return Ok(Outcome::UpToDate(self.current.clone()));
        }
        let method = InstallMethod::detect(self.program);
        if !method.self_updates() {
            return Ok(Outcome::Available {
                version: rel.version,
                method,
                hint: method.hint(self.program),
            });
        }
        self.apply(&rel).await?;
        Ok(Outcome::Updated {
            from: self.current.clone(),
            to: rel.version,
        })
    }
}

/// Grava o novo binário ao lado do atual e o troca de forma atômica
/// (no Windows, `self_replace` cuida de trocar um .exe em execução).
fn install(binary: &[u8]) -> Result<()> {
    let exe = std::env::current_exe()?.canonicalize()?;
    let dir = exe.parent().context("executável sem diretório")?;
    let mut tmp = tempfile::Builder::new()
        .prefix(".tmuxlive-update-")
        .tempfile_in(dir)
        .with_context(|| format!("sem permissão de escrita em {}", dir.display()))?;
    std::io::Write::write_all(&mut tmp, binary)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(tmp.path(), std::fs::Permissions::from_mode(0o755))?;
    }
    self_replace::self_replace(tmp.path()).context("não foi possível substituir o executável")?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    // Chave e assinatura geradas com OpenSSL só para os testes
    // (openssl genpkey -algorithm ed25519; openssl pkeyutl -sign -rawin).
    const TEST_PUB: &str = "QSDvXI1zVnEvabeRpGbmSuTSbtP9wJYx/RfL2Z9VIaA=";
    const TEST_MANIFEST: &str = "abc123  tmuxlive-v1.0.0-x86_64-unknown-linux-musl.tar.gz\n";
    const TEST_SIG: &str = "7OWw5hO7AeFvrnRog+2nRHdrkmjriDGcOMo+QjzRkHp4WQJQi9UislBLe3y43F47jtQwd03anQQB5x4O+k9jCQ==";

    fn test_key() -> VerifyingKey {
        let raw = base64::engine::general_purpose::STANDARD.decode(TEST_PUB).unwrap();
        VerifyingKey::from_bytes(&raw.try_into().unwrap()).unwrap()
    }

    #[test]
    fn openssl_signature_verifies() {
        verify_manifest(&test_key(), TEST_MANIFEST.as_bytes(), TEST_SIG).unwrap();
    }

    #[test]
    fn tampered_manifest_is_rejected() {
        let tampered = TEST_MANIFEST.replace("abc123", "abc124");
        assert!(verify_manifest(&test_key(), tampered.as_bytes(), TEST_SIG).is_err());
        assert!(verify_manifest(&test_key(), TEST_MANIFEST.as_bytes(), "bad").is_err());
    }

    #[test]
    fn manifest_parsing() {
        let h = "a".repeat(64);
        let m = parse_manifest(&format!("{h}  a.tar.gz\n{h} *b.tar.gz\nlixo\n"));
        assert_eq!(m.get("a.tar.gz"), Some(&h));
        assert_eq!(m.get("b.tar.gz"), Some(&h));
        assert_eq!(m.len(), 2);
        assert_eq!(
            sha256_hex(b"abc"),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
    }

    #[test]
    fn extracts_binary_from_targz() {
        let mut tar = tar::Builder::new(Vec::new());
        for (path, data) in [("pkg/README.md", &b"leia"[..]), ("pkg/tmuxlive", &b"\x7fELF-fake"[..])] {
            let mut h = tar::Header::new_gnu();
            h.set_size(data.len() as u64);
            h.set_mode(0o755);
            h.set_cksum();
            tar.append_data(&mut h, path, data).unwrap();
        }
        let mut gz = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::fast());
        std::io::Write::write_all(&mut gz, &tar.into_inner().unwrap()).unwrap();
        let targz = gz.finish().unwrap();
        assert_eq!(extract_binary(&targz, "tmuxlive").unwrap(), b"\x7fELF-fake");
        assert!(extract_binary(&targz, "tmuxlive-server").is_err());
    }

    #[test]
    fn install_method_detection() {
        let none = |_: &Path| false;
        let dpkg = |p: &Path| p == Path::new("/var/lib/dpkg/info/tmuxlive.list");
        let pacman = |p: &Path| p == Path::new("/var/lib/pacman/local");
        let rpm = |p: &Path| p == Path::new("/var/lib/rpm");
        let c = Program::Client;
        assert_eq!(
            detect_from(Path::new("/usr/bin/tmuxlive"), false, c, &dpkg),
            InstallMethod::Deb
        );
        assert_eq!(
            detect_from(Path::new("/usr/bin/tmuxlive"), false, c, &pacman),
            InstallMethod::Arch
        );
        assert_eq!(
            detect_from(Path::new("/usr/bin/tmuxlive"), false, c, &rpm),
            InstallMethod::Rpm
        );
        assert_eq!(
            detect_from(Path::new("/app/bin/tmuxlive"), false, c, &none),
            InstallMethod::Flatpak
        );
        assert_eq!(
            detect_from(Path::new("/x/tmuxlive"), true, c, &none),
            InstallMethod::Flatpak
        );
        assert_eq!(
            detect_from(
                Path::new("/opt/homebrew/Cellar/tmuxlive/1.0/bin/tmuxlive"),
                false,
                c,
                &none
            ),
            InstallMethod::Homebrew
        );
        assert_eq!(
            detect_from(Path::new("/usr/local/bin/tmuxlive"), false, c, &dpkg),
            InstallMethod::Standalone
        );
        assert_eq!(
            detect_from(Path::new("/home/u/.local/bin/tmuxlive"), false, c, &rpm),
            InstallMethod::Standalone
        );
        assert!(InstallMethod::Standalone.self_updates());
        assert!(!InstallMethod::Deb.self_updates());
    }

    #[test]
    fn archive_names() {
        assert!(archive_name("v1.2.3", Program::Server).starts_with("tmuxlive-v1.2.3-"));
        let linux = "x86_64-unknown-linux-gnu";
        assert_eq!(release_target_for(linux, Program::Server), "x86_64-unknown-linux-musl");
        assert_eq!(release_target_for("x86_64-unknown-linux-musl", Program::Client), linux);
        assert_eq!(
            release_target_for("aarch64-apple-darwin", Program::Client),
            "aarch64-apple-darwin"
        );
    }
}
