//! Community and project links: the Discord button (header, About, Home) and the link list.
//! Icons are Lucide's (ISC); Discord's own logo is a trademark, so the button uses a chat icon
//! on Discord's colour with the word "Discord".

use egui::{Color32, CornerRadius, Sense, Ui, vec2};

use crate::theme::{self, Tokens};
use crate::{VectorcraftApp, icons};

/// Discord's brand colour (a colour, not a logo).
const DISCORD: Color32 = Color32::from_rgb(0x58, 0x65, 0xF2);

/// The Discord button's label, height and width.
fn discord_layout(ui: &Ui, large: bool) -> (std::sync::Arc<egui::Galley>, f32, f32) {
    let (h, font, label) =
        if large { (36.0, theme::semibold(14.0), tl!("Join our Discord")) } else { (24.0, egui::FontId::proportional(12.0), "Discord") };
    let galley = ui.painter().layout_no_wrap(label.to_string(), font, Color32::PLACEHOLDER);
    let w = galley.size().x + h * 0.55 + h * 0.9;
    (galley, h, w)
}

/// The Discord button's width (the app bar drops it when space runs out).
pub fn discord_width(ui: &Ui, large: bool) -> f32 {
    discord_layout(ui, large).2
}

/// The Discord button: compact and quiet for the app bar, large for About / Home.
pub fn discord_button(app: &mut VectorcraftApp, ui: &mut Ui, large: bool) -> egui::Response {
    let (galley, h, w) = discord_layout(ui, large);
    let icon = h * 0.55;
    let (r, resp) = ui.allocate_exact_size(vec2(w, h), Sense::click());
    let at = egui::pos2(0.0, r.center().y - galley.size().y / 2.0);
    let ir = egui::Rect::from_center_size(r.left_center() + vec2(h * 0.35 + icon / 2.0, 0.0), vec2(icon, icon));
    if large {
        let fill = if resp.hovered() { DISCORD.gamma_multiply(0.85) } else { DISCORD };
        ui.painter().rect_filled(r, CornerRadius::same((h / 2.0) as u8), fill);
        icons::paint(ui, "message-circle", ir, Color32::WHITE);
        ui.painter().galley(egui::pos2(ir.right() + h * 0.2, at.y), galley, Color32::WHITE);
    } else {
        // In the app bar it stays quiet: a soft button with Discord's colour on its icon alone.
        let t = Tokens::get(ui.ctx());
        ui.painter().rect_filled(r, CornerRadius::same(6), if resp.hovered() { t.hover } else { t.button });
        icons::paint(ui, "message-circle", ir, DISCORD);
        ui.painter().galley(egui::pos2(ir.right() + h * 0.2, at.y), galley, if resp.hovered() { t.text_strong } else { t.text });
    }
    let resp = resp.on_hover_text(tl!("Join the ArtCraft community on Discord (discord.gg/artcraft)"));
    if resp.clicked() {
        app.open_link("help.discord");
    }
    resp
}

/// A phone number configured beside the desktop executable, never read from a document.
#[cfg(not(target_arch = "wasm32"))]
fn support_number() -> Option<&'static str> {
    static NUMBER: std::sync::OnceLock<Option<String>> = std::sync::OnceLock::new();
    NUMBER
        .get_or_init(|| {
            let path = std::env::current_exe().ok()?.parent()?.join("support-whatsapp.txt");
            let number = std::fs::read_to_string(path).ok()?;
            let number = number.trim();
            if (10..=15).contains(&number.len()) && number.bytes().all(|b| b.is_ascii_digit()) { Some(number.to_owned()) } else { None }
        })
        .as_deref()
}

#[cfg(target_arch = "wasm32")]
fn support_number() -> Option<&'static str> {
    None
}

/// Only configured digits enter this URL; the message is fixed and already percent-encoded.
fn support_url(number: &str) -> String {
    format!("https://wa.me/{number}?text=Ol%C3%A1%21%20Vim%20pelo%20Fork%20e%20preciso%20de%20ajuda%20com%3A%20")
}

/// Configured support replaces the app-bar community button; absent configuration keeps it usable.
pub fn support_width(ui: &Ui) -> f32 {
    if support_number().is_some() {
        ui.painter().layout_no_wrap("WhatsApp".into(), egui::FontId::proportional(12.0), Color32::PLACEHOLDER).size().x + 34.8
    } else {
        discord_width(ui, false)
    }
}

pub fn support_button(app: &mut VectorcraftApp, ui: &mut Ui) {
    let Some(number) = support_number() else {
        discord_button(app, ui, false);
        return;
    };
    // Draw the chat and handset as vector shapes, keeping them sharp at any display scale.
    let height = 24.0;
    let text = ui.painter().layout_no_wrap("WhatsApp".into(), egui::FontId::proportional(12.0), Color32::PLACEHOLDER);
    let (rect, response) = ui.allocate_exact_size(vec2(support_width(ui), height), Sense::click());
    let tokens = Tokens::get(ui.ctx());
    ui.painter().rect_filled(rect, CornerRadius::same(6), if response.hovered() { tokens.hover } else { tokens.button });
    let center = rect.left_center() + vec2(13.0, 0.0);
    let green = Color32::from_rgb(0x25, 0xD3, 0x66);
    ui.painter().circle_filled(center, 7.0, green);
    ui.painter().add(egui::Shape::convex_polygon(
        vec![center + vec2(-5.5, 3.0), center + vec2(-6.0, 7.0), center + vec2(-2.0, 5.5)],
        green,
        egui::Stroke::NONE,
    ));
    let handset =
        [(-2.5, -3.0), (-3.2, -1.7), (-2.6, 0.0), (-1.0, 1.7), (0.8, 2.7), (2.5, 2.3)].into_iter().map(|(x, y)| center + vec2(x, y)).collect();
    ui.painter().add(egui::Shape::line(handset, egui::Stroke::new(1.6, Color32::WHITE)));
    ui.painter().galley(rect.left_center() + vec2(25.0, -text.size().y / 2.0), text, tokens.text);
    let response = response.on_hover_text("Pedir ajuda pelo WhatsApp");
    if response.clicked() && app.refuse_automation("support.whatsapp").is_ok() {
        app.open_url(&support_url(number));
    }
}

/// One link row: icon, label, opens the command's URL.
fn link(app: &mut VectorcraftApp, ui: &mut Ui, icon: &str, label: &str, cmd: &str, url: &str) {
    let t = Tokens::get(ui.ctx());
    ui.horizontal(|ui| {
        icons::icon(ui, icon, 16.0, t.icon);
        let r = ui.add(egui::Button::new(egui::RichText::new(label).color(t.accent).size(13.0)).frame(false)).on_hover_text(url);
        if r.clicked() {
            app.open_link(cmd);
        }
    });
}

/// The Discord button and the website / app page / GitHub links.
pub fn links(app: &mut VectorcraftApp, ui: &mut Ui) {
    discord_button(app, ui, true);
    ui.add_space(8.0);
    let l = app.session.execute("help.links", &serde_json::json!({})).unwrap_or_default();
    let s = |k: &str| l[k].as_str().unwrap_or("").to_string();
    link(app, ui, "globe", tl!("ArtCraft website"), "help.website", &s("website"));
    link(app, ui, "external-link", tl!("VectorCraft on getartcraft.com"), "help.appPage", &s("appPage"));
    link(app, ui, "git-branch", tl!("Source code on GitHub"), "help.github", &s("github"));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn whatsapp_link_identifies_fork_and_leaves_room_for_the_question() {
        assert_eq!(
            support_url("5511999999999"),
            "https://wa.me/5511999999999?text=Ol%C3%A1%21%20Vim%20pelo%20Fork%20e%20preciso%20de%20ajuda%20com%3A%20"
        );
    }

    #[test]
    fn link_clicks_open_the_right_urls() {
        use std::sync::{Arc, Mutex};
        let opened = Arc::new(Mutex::new(vec![]));
        let o = opened.clone();
        let services = crate::Services { open_url: Some(Box::new(move |u: &str| o.lock().unwrap().push(u.to_string()))), ..Default::default() };
        let mut app = VectorcraftApp::new(vectorcraft_engine::Session::new(), services);
        for id in ["help.discord", "help.website", "help.appPage", "help.github"] {
            crate::menus::invoke(&mut app, id, serde_json::json!({}));
        }
        assert_eq!(
            *opened.lock().unwrap(),
            [
                "https://discord.gg/artcraft",
                "https://getartcraft.com",
                "https://getartcraft.com/apps/vectorcraft",
                "https://github.com/storytold/vectorcraft"
            ]
        );
        // The control channel / MCP path returns the URL without opening a browser.
        let v = app.run("help.discord", serde_json::json!({})).unwrap();
        assert_eq!(v["url"], "https://discord.gg/artcraft");
        assert_eq!(opened.lock().unwrap().len(), 4);
        let ctx = egui::Context::default();
        theme::install_fonts(&ctx);
        let mut out = ctx.run_ui(egui::RawInput::default(), |ui| links(&mut app, ui));
        out.textures_delta.clear();
    }
}
