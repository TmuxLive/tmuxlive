//! Fontes do sistema como alternativa às embutidas no egui, que não cobrem
//! símbolos (✓), CJK nem os ícones de prompts (Nerd Fonts). Cada fonte
//! encontrada entra no fim das famílias monoespaçada e proporcional: só é
//! usada para os caracteres que as anteriores não têm.

use std::{path::PathBuf, sync::Arc};

use eframe::egui::{self, FontData, FontDefinitions, FontFamily};

/// (arquivo, índice dentro de um .ttc)
type FontFile = (PathBuf, u32);

#[cfg(all(unix, not(target_os = "macos")))]
fn candidates() -> Vec<FontFile> {
    // pede ao fontconfig uma fonte monoespaçada que tenha cada caractere
    // (funciona também dentro do Flatpak, que expõe as fontes do sistema)
    let queries = [
        "monospace:charset=2713", // ✓ e símbolos
        "monospace:charset=e0b0", // separadores do powerline
        "monospace:charset=f015", // ícones Nerd Fonts
        "monospace:charset=2800", // braille (gráficos de htop/btop)
        "monospace:charset=65e5", // CJK
    ];
    let mut out = Vec::new();
    for q in queries {
        let Ok(o) = std::process::Command::new("fc-match")
            .args(["-f", "%{file}\n%{index}", q])
            .output()
        else {
            break; // sem fontconfig
        };
        let s = String::from_utf8_lossy(&o.stdout);
        let mut lines = s.lines();
        if let (Some(file), Some(index)) = (lines.next(), lines.next()) {
            out.push((PathBuf::from(file), index.trim().parse().unwrap_or(0)));
        }
    }
    out
}

#[cfg(target_os = "macos")]
fn candidates() -> Vec<FontFile> {
    [
        "/System/Library/Fonts/Menlo.ttc",
        "/System/Library/Fonts/Apple Symbols.ttf",
        "/System/Library/Fonts/Hiragino Sans GB.ttc",
    ]
    .into_iter()
    .map(|p| (PathBuf::from(p), 0))
    .collect()
}

#[cfg(windows)]
fn candidates() -> Vec<FontFile> {
    let dir = std::env::var_os("WINDIR").map_or_else(|| PathBuf::from(r"C:\Windows"), PathBuf::from);
    ["consola.ttf", "seguisym.ttf", "YuGothR.ttc", "msgothic.ttc"]
        .into_iter()
        .map(|f| (dir.join("Fonts").join(f), 0))
        .collect()
}

/// Fonte sem serifa regular do sistema, para a interface (a embutida no egui é
/// leve demais para texto pequeno).
fn ui_font() -> Option<FontFile> {
    #[cfg(all(unix, not(target_os = "macos")))]
    {
        let o = std::process::Command::new("fc-match")
            .args(["-f", "%{file}\n%{index}", "sans-serif:style=Regular"])
            .output()
            .ok()?;
        let s = String::from_utf8_lossy(&o.stdout).to_string();
        let mut lines = s.lines();
        Some((PathBuf::from(lines.next()?), lines.next()?.trim().parse().unwrap_or(0)))
    }
    #[cfg(target_os = "macos")]
    {
        Some((PathBuf::from("/System/Library/Fonts/Helvetica.ttc"), 0))
    }
    #[cfg(windows)]
    {
        let dir = std::env::var_os("WINDIR").map_or_else(|| PathBuf::from(r"C:\Windows"), PathBuf::from);
        Some((dir.join("Fonts").join("segoeui.ttf"), 0))
    }
}

pub fn install(ctx: &egui::Context) {
    let mut defs = FontDefinitions::default();
    if let Some((path, index)) = ui_font()
        && let Ok(bytes) = std::fs::read(&path)
    {
        let mut data = FontData::from_owned(bytes);
        data.index = index;
        defs.font_data.insert("sys:ui".into(), Arc::new(data));
        defs.families
            .entry(FontFamily::Proportional)
            .or_default()
            .insert(0, "sys:ui".into());
    }
    let mut seen = std::collections::HashSet::new();
    for (path, index) in candidates() {
        if !seen.insert((path.clone(), index)) {
            continue; // o fontconfig devolve a mesma fonte para nomes que não tem
        }
        let Ok(bytes) = std::fs::read(&path) else { continue };
        let name = format!("sys:{}#{index}", path.display());
        let mut data = FontData::from_owned(bytes);
        data.index = index;
        defs.font_data.insert(name.clone(), Arc::new(data));
        for fam in [FontFamily::Monospace, FontFamily::Proportional] {
            defs.families.entry(fam).or_default().push(name.clone());
        }
    }
    ctx.set_fonts(defs);
}
