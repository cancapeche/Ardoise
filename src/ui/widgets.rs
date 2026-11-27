//! Éléments de dessin partagés : palette, lignes de carte, en-têtes, petites pastilles.
//! Design maison : ardoise sombre, liseré coloré selon la rareté, pastille de coût ronde.

use std::collections::HashMap;

use eframe::egui::{
    self, epaint::Mesh, Align2, Color32, FontId, Pos2, Rect, RichText, Sense, Stroke, TextureHandle,
};

use ardoise::db::Stat;
use ardoise::images::Kind;
use ardoise::tracker::CardRow;

pub const SLATE: Color32 = Color32::from_rgb(28, 32, 38);
pub const SLATE_LIGHT: Color32 = Color32::from_rgb(40, 46, 54);
pub const CHALK: Color32 = Color32::from_rgb(232, 230, 222);
pub const CHALK_DIM: Color32 = Color32::from_rgb(130, 132, 130);
pub const ACCENT: Color32 = Color32::from_rgb(232, 176, 76);
pub const COST_BG: Color32 = Color32::from_rgb(44, 96, 150);
/// Palette pour daltoniens (bleu / orange au lieu de vert / rouge).
static COLORBLIND: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

pub fn set_colorblind(on: bool) {
    COLORBLIND.store(on, std::sync::atomic::Ordering::Relaxed);
}

fn cb() -> bool {
    COLORBLIND.load(std::sync::atomic::Ordering::Relaxed)
}

/// Victoire / défaite.
pub fn win() -> Color32 {
    if cb() { Color32::from_rgb(70, 145, 235) } else { Color32::from_rgb(98, 178, 108) }
}
pub fn loss() -> Color32 {
    if cb() { Color32::from_rgb(235, 145, 40) } else { Color32::from_rgb(204, 92, 84) }
}
pub const CREATED: Color32 = Color32::from_rgb(34, 52, 40);
pub const SYNERGY: Color32 = Color32::from_rgb(110, 190, 220);
/// Lignes de deck : fond uni, gemme de coût, quantité et surbrillances.
pub const BAR_BG: Color32 = Color32::from_rgb(49, 49, 49);
pub const GEM_BLUE: Color32 = Color32::from_rgb(49, 134, 222);
pub const GOLD: Color32 = Color32::from_rgb(240, 195, 72);
/// Surbrillances : carte en main / dernière piochée.
pub fn hl_green() -> Color32 {
    if cb() { Color32::from_rgb(70, 150, 255) } else { Color32::from_rgb(51, 204, 51) }
}
pub fn hl_orange() -> Color32 {
    if cb() { Color32::from_rgb(240, 210, 50) } else { Color32::from_rgb(204, 153, 51) }
}
pub const HL_TEAL: Color32 = Color32::from_rgb(51, 204, 204);

#[allow(dead_code)]
pub fn rarity_color(r: i32) -> Color32 {
    match r {
        3 => Color32::from_rgb(70, 140, 230),  // rare
        4 => Color32::from_rgb(170, 90, 220),  // épique
        5 => Color32::from_rgb(240, 150, 40),  // légendaire
        _ => Color32::from_rgb(150, 150, 150), // commune / gratuite
    }
}

pub fn with_alpha(c: Color32, a: f32) -> Color32 {
    Color32::from_rgba_unmultiplied(c.r(), c.g(), c.b(), (a.clamp(0.0, 1.0) * 255.0) as u8)
}

pub fn rgb(c: [u8; 3]) -> Color32 {
    Color32::from_rgb(c[0], c[1], c[2])
}

/// Textures des images de cartes déjà chargées.
pub type Textures = HashMap<(Kind, String), TextureHandle>;

#[derive(Clone)]
pub struct RowStyle {
    pub scale: f32,
    pub opacity: f32,
    pub show_pct: bool,
    pub images: bool,
}

/// Mise en évidence d'une ligne.
#[derive(Default, Clone, Copy)]
pub struct RowMarks {
    pub in_hand: bool,
    pub last_drawn: bool,
    pub synergy: bool,
    pub discarded: bool,
}

/// Ligne de carte. `played_mode` : affiche « ×n » (cartes jouées par l'adversaire).
/// Renvoie le rectangle de la ligne (pour le survol).
/// Résultat du dessin d'une ligne : zone de la ligne et, pour une carte créée, zone de
/// l'icône « cadeau » (survol = carte qui l'a créée).
pub struct RowOut {
    pub rect: Rect,
    pub gift: Option<Rect>,
}

/// Petite icône « cadeau » (carte créée par une autre).
pub fn gift_icon(p: &egui::Painter, c: Pos2, size: f32) {
    let s = size;
    let body = Rect::from_center_size(
        Pos2::new(c.x, c.y + s * 0.15),
        egui::vec2(s * 0.8, s * 0.55),
    );
    let lid = Rect::from_center_size(
        Pos2::new(c.x, c.y - s * 0.18),
        egui::vec2(s * 0.92, s * 0.2),
    );
    let red = Color32::from_rgb(196, 64, 70);
    let gold = Color32::from_rgb(240, 196, 80);
    p.rect_filled(body, 1.5, red);
    p.rect_filled(lid, 1.0, Color32::from_rgb(214, 80, 86));
    p.rect_filled(
        Rect::from_center_size(
            Pos2::new(c.x, c.y + s * 0.05),
            egui::vec2(s * 0.14, s * 0.75),
        ),
        0.0,
        gold,
    );
    p.circle_filled(Pos2::new(c.x - s * 0.14, c.y - s * 0.34), s * 0.12, gold);
    p.circle_filled(Pos2::new(c.x + s * 0.14, c.y - s * 0.34), s * 0.12, gold);
}

pub fn card_row(
    ui: &mut egui::Ui,
    r: &CardRow,
    st: &RowStyle,
    played_mode: bool,
    marks: RowMarks,
    tex: &Textures,
) -> RowOut {
    // Mise en page « bandeau » (étudiée sur HDT, redessinée ici) :
    // [coût] [nom sur fond uni ……… fondu → illustration] [quantité / ★]
    let h = 30.0 * st.scale;
    let w = ui.available_width();
    let (alloc, _) = ui.allocate_exact_size(egui::vec2(w, h), Sense::hover());
    // la ligne déborde sur l'espacement vertical : les cartes se touchent, sans interstice
    let gap = ui.spacing().item_spacing.y.max(0.0);
    let rect = Rect::from_min_max(alloc.min, Pos2::new(alloc.max.x, alloc.max.y + gap));
    let h = rect.height();
    let p = ui.painter().with_clip_rect(rect.intersect(ui.clip_rect()));
    let empty = !played_mode && r.remaining == 0;
    // Lignes toujours opaques : avec la transparence, les couleurs se mélangeaient au fond
    // noir de la fenêtre et les cartes paraissaient ternes.
    let a = 1.0;
    let bg = if r.added || r.created_in_hand {
        CREATED
    } else if r.discarded {
        Color32::from_rgb(70, 36, 34)
    } else {
        BAR_BG
    };
    let n = if played_mode { r.total } else { r.remaining };
    let legendary = r.rarity == 5;
    let show_box = n >= 2 || legendary;
    let box_w = if show_box { h } else { 0.0 };
    let body_right = rect.max.x - box_w;

    // 1. fond uni (visible seulement sans image)
    p.rect_filled(rect, 0.0, bg);

    // 2. illustration sur toute la ligne, du coût jusqu'au bord droit, en pleines couleurs ;
    //    seul un léger dégradé sombre à gauche garde le nom lisible (plus de bloc uni).
    if st.images {
        if let Some(t) = tex.get(&(Kind::Tile, r.card_id.clone())) {
            let [tw, th] = t.size();
            let tex_ratio = tw as f32 / th.max(1) as f32;
            // illustration étroite (bandeau rogné) : on ne l'étire pas sur toute la ligne
            let full_w = body_right - (rect.min.x + h);
            let img_w = full_w.min(h * tex_ratio * 2.0);
            let narrow = img_w < full_w - 0.5;
            let img = Rect::from_min_max(
                Pos2::new(body_right - img_w, rect.min.y),
                Pos2::new(body_right, rect.max.y),
            );
            let box_ratio = img.width() / img.height().max(1.0);
            let uv = if box_ratio > tex_ratio {
                let v = (tex_ratio / box_ratio).clamp(0.0, 1.0);
                let v0 = (1.0 - v) * 0.5;
                Rect::from_min_max(Pos2::new(0.0, v0), Pos2::new(1.0, v0 + v))
            } else {
                // trop large : on garde la partie droite (là où est le sujet)
                let u = (box_ratio / tex_ratio).clamp(0.0, 1.0);
                Rect::from_min_max(Pos2::new(1.0 - u, 0.0), Pos2::new(1.0, 1.0))
            };
            p.image(t.id(), img, uv, Color32::WHITE);
            let shade = if narrow {
                bg
            } else if r.discarded {
                Color32::from_rgb(60, 20, 18)
            } else {
                Color32::from_rgb(14, 14, 18)
            };
            let top_a = if narrow { 1.0 } else { 0.80 };
            gradient(
                &p,
                Rect::from_min_max(img.min, Pos2::new(img.min.x + img.width() * 0.66, rect.max.y)),
                with_alpha(shade, top_a),
                with_alpha(shade, 0.0),
            );
        }
    }

    // 3. case de quantité (×2…) ou étoile de légendaire
    if show_box {
        let b = Rect::from_min_max(Pos2::new(body_right, rect.min.y), rect.max);
        p.rect_filled(b, 0.0, Color32::from_rgb(30, 30, 35));
        p.line_segment([b.left_top(), b.left_bottom()], Stroke::new(1.0_f32, INK));
        if n >= 2 {
            outlined_text(&p, b.center(), Align2::CENTER_CENTER, &n.to_string(), 0.56 * h, b.width(), GOLD, true);
        } else {
            star(&p, b.center(), 0.30 * h, GOLD);
        }
    }

    // 4. gemme de coût
    let gem = Rect::from_min_size(rect.min, egui::vec2(h, h));
    p.rect_filled(gem, 0.0, GEM_BLUE);
    {
        // reflet : haut plus clair, bas plus sombre
        let top = Rect::from_min_max(gem.min, Pos2::new(gem.max.x, gem.center().y));
        p.rect_filled(top, 0.0, with_alpha(Color32::WHITE, 0.10));
        let _ = a;
    }
    p.rect_stroke(gem, 0.0, Stroke::new(1.0_f32, INK), egui::StrokeKind::Inside);
    outlined_text(&p, gem.center(), Align2::CENTER_CENTER, &r.cost.to_string(), 0.62 * h, h - 4.0, Color32::WHITE, true);

    // 5. nom (contour noir ; rétrécit au lieu d'être coupé)
    let txt_col = if r.discarded { Color32::from_rgb(240, 150, 140) } else { Color32::WHITE };
    let name = if r.added {
        format!("+ {}", r.name)
    } else if r.created_in_hand {
        format!("{} (créée)", r.name)
    } else {
        r.name.clone()
    };
    let mut name_x = gem.max.x + 5.0 * st.scale;
    let gift = r.created_by.as_ref().map(|_| {
        let c = Pos2::new(name_x + 7.0 * st.scale, rect.center().y);
        gift_icon(&p, c, 14.0 * st.scale);
        name_x += 17.0 * st.scale;
        Rect::from_center_size(c, egui::vec2(16.0 * st.scale, h))
    });
    let pct = if st.show_pct && !played_mode && r.remaining > 0 && !r.created_in_hand {
        Some(format!("{:.0}%", r.draw_chance * 100.0))
    } else {
        None
    };
    let pct_w = if pct.is_some() { 30.0 * st.scale } else { 0.0 };
    let name_max = (body_right - pct_w - 4.0 * st.scale - name_x).max(10.0);
    let name_rect = Rect::from_min_max(
        Pos2::new(name_x, rect.min.y),
        Pos2::new(name_x + name_max, rect.max.y),
    );
    outlined_text(
        &p,
        Pos2::new(name_x, rect.center().y),
        Align2::LEFT_CENTER,
        &name,
        0.47 * h,
        name_max,
        txt_col,
        false,
    );
    if let Some(t) = pct {
        outlined_text(
            &p,
            Pos2::new(body_right - 4.0 * st.scale, rect.center().y),
            Align2::RIGHT_CENTER,
            &t,
            0.36 * h,
            pct_w,
            CHALK,
            false,
        );
    }

    // 6. carte épuisée : voile sombre
    if empty {
        p.rect_filled(rect, 0.0, with_alpha(Color32::from_rgb(10, 10, 13), 0.66));
    }

    // 7. cadre fin + mises en évidence (bord + léger voile)
    p.rect_stroke(rect, 0.0, Stroke::new(1.0_f32, INK), egui::StrokeKind::Inside);
    let hl = if marks.synergy {
        Some(HL_TEAL)
    } else if marks.last_drawn {
        Some(hl_orange())
    } else if marks.in_hand {
        Some(hl_green())
    } else {
        None
    };
    if let Some(c) = hl {
        p.rect_filled(rect, 0.0, with_alpha(c, 0.10));
        p.rect_stroke(rect, 0.0, Stroke::new(2.0_f32, c), egui::StrokeKind::Inside);
    }
    if marks.discarded {
        outlined_text(
            &p,
            Pos2::new(name_rect.max.x, rect.center().y),
            Align2::RIGHT_CENTER,
            "brûlée",
            0.36 * h,
            60.0,
            loss(),
            false,
        );
    }
    RowOut { rect, gift }
}

/// Texte blanc (ou coloré) à contour noir de 1 px, réduit pour tenir dans `max_w`.
#[allow(clippy::too_many_arguments)]
fn outlined_text(
    p: &egui::Painter,
    pos: Pos2,
    align: Align2,
    text: &str,
    size: f32,
    max_w: f32,
    color: Color32,
    bold: bool,
) {
    let family = if bold {
        egui::FontFamily::Monospace
    } else {
        egui::FontFamily::Proportional
    };
    let mut fs = size;
    let mut g = p.layout_no_wrap(text.to_string(), FontId::new(fs, family.clone()), color);
    if g.size().x > max_w && max_w > 0.0 {
        fs = (fs * max_w / g.size().x).max(size * 0.6);
        g = p.layout_no_wrap(text.to_string(), FontId::new(fs, family.clone()), color);
    }
    let r = align.anchor_size(pos, g.size());
    let font = FontId::new(fs, family);
    for (dx, dy) in [(-1.0, 0.0), (1.0, 0.0), (0.0, -1.0), (0.0, 1.0), (-1.0, -1.0), (1.0, 1.0), (-1.0, 1.0), (1.0, -1.0)] {
        p.text(r.min + egui::vec2(dx, dy), Align2::LEFT_TOP, text, font.clone(), INK);
    }
    p.galley(r.min, g, color);
}

/// Étoile à 5 branches (légendaire seule).
fn star(p: &egui::Painter, c: Pos2, r: f32, color: Color32) {
    let pts: Vec<Pos2> = (0..10)
        .map(|i| {
            let ang = -std::f32::consts::FRAC_PI_2 + i as f32 * std::f32::consts::PI / 5.0;
            let rr = if i % 2 == 0 { r } else { r * 0.45 };
            Pos2::new(c.x + rr * ang.cos(), c.y + rr * ang.sin())
        })
        .collect();
    // éventail depuis le centre (le polygone étoilé n'est pas convexe)
    let mut m = Mesh::default();
    m.colored_vertex(c, color);
    for q in &pts {
        m.colored_vertex(*q, color);
    }
    for i in 0..10u32 {
        m.add_triangle(0, 1 + i, 1 + (i + 1) % 10);
    }
    p.add(egui::Shape::mesh(m));
    p.add(egui::Shape::closed_line(pts, Stroke::new(1.0_f32, INK)));
}

/// Rectangle horizontal en dégradé (couleur `left` à gauche -> `right` à droite).
fn gradient(p: &egui::Painter, r: Rect, left: Color32, right: Color32) {
    if r.width() <= 0.0 {
        return;
    }
    let mut m = Mesh::default();
    m.colored_vertex(r.left_top(), left);
    m.colored_vertex(r.right_top(), right);
    m.colored_vertex(r.right_bottom(), right);
    m.colored_vertex(r.left_bottom(), left);
    m.add_triangle(0, 1, 2);
    m.add_triangle(0, 2, 3);
    p.add(egui::Shape::mesh(m));
}

/// En-tête d'overlay : titre, sous-titre et compteur de tours bien visible à droite.
pub fn header_box(
    ui: &mut egui::Ui,
    title: &str,
    subtitle: &str,
    turn: Option<u32>,
    color: Color32,
    st: &RowStyle,
) {
    let h = 40.0 * st.scale;
    let (rect, _) = ui.allocate_exact_size(egui::vec2(ui.available_width(), h), Sense::hover());
    let p = ui.painter();
    p.rect_filled(rect, 6.0, with_alpha(SLATE, st.opacity.max(0.6)));
    p.rect_filled(
        Rect::from_min_size(rect.min, egui::vec2(rect.width(), 3.0 * st.scale)),
        2.0,
        color,
    );
    let right_w = if turn.is_some() { 54.0 * st.scale } else { 0.0 };
    let clip = p.with_clip_rect(Rect::from_min_max(
        rect.min,
        Pos2::new(rect.max.x - right_w, rect.max.y),
    ));
    clip.text(
        rect.min + egui::vec2(10.0, 15.0 * st.scale),
        Align2::LEFT_CENTER,
        title,
        FontId::proportional(15.0 * st.scale),
        CHALK,
    );
    clip.text(
        rect.min + egui::vec2(10.0, 31.0 * st.scale),
        Align2::LEFT_CENTER,
        subtitle,
        FontId::proportional(11.5 * st.scale),
        CHALK_DIM,
    );
    if let Some(t) = turn {
        let x = rect.max.x - 8.0;
        p.text(
            Pos2::new(x, rect.min.y + 13.0 * st.scale),
            Align2::RIGHT_CENTER,
            "TOUR",
            FontId::proportional(9.5 * st.scale),
            CHALK_DIM,
        );
        p.text(
            Pos2::new(x, rect.min.y + 28.0 * st.scale),
            Align2::RIGHT_CENTER,
            t.to_string(),
            FontId::proportional(19.0 * st.scale),
            ACCENT,
        );
    }
}

/// Petite ligne de texte d'overlay sur fond ardoise.
pub fn info_line(ui: &mut egui::Ui, text: impl Into<String>, color: Color32, st: &RowStyle) {
    let text = text.into();
    let h = 20.0 * st.scale;
    let (rect, _) = ui.allocate_exact_size(egui::vec2(ui.available_width(), h), Sense::hover());
    ui.painter().rect_filled(
        rect.shrink2(egui::vec2(0.0, 1.0)),
        4.0,
        with_alpha(SLATE, st.opacity),
    );
    ui.painter().with_clip_rect(rect).text(
        rect.left_center() + egui::vec2(8.0, 0.0),
        Align2::LEFT_CENTER,
        text,
        FontId::proportional(12.0 * st.scale),
        color,
    );
}



pub fn mana_curve(ui: &mut egui::Ui, curve: &[u32; 8]) {
    let max = (*curve.iter().max().unwrap_or(&1)).max(1) as f32;
    let (rect, _) = ui.allocate_exact_size(
        egui::vec2(ui.available_width().min(320.0), 70.0),
        Sense::hover(),
    );
    let w = rect.width() / 8.0;
    for (i, n) in curve.iter().enumerate() {
        let h = (*n as f32 / max) * 46.0;
        let x = rect.min.x + i as f32 * w;
        let bar = Rect::from_min_max(
            Pos2::new(x + 4.0, rect.max.y - 16.0 - h),
            Pos2::new(x + w - 4.0, rect.max.y - 16.0),
        );
        ui.painter().rect_filled(bar, 3.0, COST_BG);
        if *n > 0 {
            ui.painter().text(
                Pos2::new(bar.center().x, bar.min.y - 7.0),
                Align2::CENTER_CENTER,
                n.to_string(),
                FontId::proportional(11.0),
                CHALK,
            );
        }
        let lbl = if i == 7 {
            "7+".to_string()
        } else {
            i.to_string()
        };
        ui.painter().text(
            Pos2::new(bar.center().x, rect.max.y - 7.0),
            Align2::CENTER_CENTER,
            lbl,
            FontId::proportional(11.0),
            CHALK_DIM,
        );
    }
}

pub fn winrate_bar(ui: &mut egui::Ui, label: &str, s: &Stat, color: Color32) {
    ui.horizontal(|ui| {
        let (r, _) = ui.allocate_exact_size(egui::vec2(160.0, 18.0), Sense::hover());
        ui.painter().with_clip_rect(r).text(
            r.left_center(),
            Align2::LEFT_CENTER,
            label,
            FontId::proportional(13.0),
            color,
        );
        let (bar, _) = ui.allocate_exact_size(egui::vec2(180.0, 14.0), Sense::hover());
        ui.painter().rect_filled(bar, 3.0, with_alpha(loss(), 0.7));
        let wr = s.winrate();
        let wbar = Rect::from_min_size(bar.min, egui::vec2(bar.width() * wr, bar.height()));
        ui.painter().rect_filled(wbar, 3.0, win());
        ui.label(
            RichText::new(format!("{:.0}%  ({}V / {}D)", wr * 100.0, s.wins, s.losses)).small(),
        );
    });
}

pub fn pct(s: &Stat) -> String {
    if s.total() == 0 {
        "–".into()
    } else {
        format!("{:.0} % ({})", s.winrate() * 100.0, s.total())
    }
}

/// Courbe du winrate jour par jour : cumulé (or) et 20 dernières parties (bleu), ligne des 50 %,
/// barres du nombre de parties par jour en bas. Survol : détail du jour.
pub fn line_chart(ui: &mut egui::Ui, pts: &[ardoise::history::DayPoint]) {
    let w = ui.available_width().min(900.0);
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(w, 190.0), Sense::hover());
    let p = ui.painter_at(rect);
    p.rect_filled(rect, 4.0, SLATE);
    let plot = Rect::from_min_max(rect.min + egui::vec2(34.0, 8.0), rect.max - egui::vec2(8.0, 34.0));
    let bars = Rect::from_min_max(Pos2::new(plot.min.x, plot.max.y + 4.0), Pos2::new(plot.max.x, rect.max.y - 4.0));
    let n = pts.len().max(2) as f32;
    let x = |i: usize| plot.min.x + plot.width() * i as f32 / (n - 1.0);
    let y = |v: f32| plot.max.y - plot.height() * v.clamp(0.0, 1.0);
    for (v, label) in [(0.0, "0%"), (0.5, "50%"), (1.0, "100%")] {
        let yy = y(v);
        p.line_segment(
            [Pos2::new(plot.min.x, yy), Pos2::new(plot.max.x, yy)],
            Stroke::new(if v == 0.5 { 1.0_f32 } else { 0.5_f32 }, with_alpha(CHALK_DIM, 0.6)),
        );
        p.text(Pos2::new(plot.min.x - 4.0, yy), Align2::RIGHT_CENTER, label, FontId::proportional(10.0), CHALK_DIM);
    }
    let maxg = pts.iter().map(|d| d.wins + d.losses).max().unwrap_or(1).max(1) as f32;
    let bw = (plot.width() / n * 0.7).clamp(2.0, 14.0);
    for (i, d) in pts.iter().enumerate() {
        let tot = (d.wins + d.losses) as f32;
        let hh = bars.height() * tot / maxg;
        let wh = bars.height() * d.wins as f32 / maxg;
        let b = Rect::from_min_max(Pos2::new(x(i) - bw / 2.0, bars.max.y - hh), Pos2::new(x(i) + bw / 2.0, bars.max.y));
        p.rect_filled(b, 1.0, with_alpha(loss(), 0.7));
        let bwin = Rect::from_min_max(Pos2::new(b.min.x, bars.max.y - wh), b.max);
        p.rect_filled(bwin, 1.0, with_alpha(win(), 0.8));
    }
    let line = |vals: Vec<f32>, c: Color32| {
        let pts: Vec<Pos2> = vals.iter().enumerate().map(|(i, v)| Pos2::new(x(i), y(*v))).collect();
        p.add(egui::Shape::line(pts, Stroke::new(2.0_f32, c)));
    };
    line(pts.iter().map(|d| d.rolling).collect(), Color32::from_rgb(110, 170, 230));
    line(pts.iter().map(|d| d.cumulative).collect(), ACCENT);
    p.text(Pos2::new(plot.min.x + 4.0, plot.min.y + 2.0), Align2::LEFT_TOP, "— cumulé", FontId::proportional(11.0), ACCENT);
    p.text(Pos2::new(plot.min.x + 70.0, plot.min.y + 2.0), Align2::LEFT_TOP, "— 20 dernières parties", FontId::proportional(11.0), Color32::from_rgb(110, 170, 230));
    if let Some(h) = resp.hover_pos() {
        let i = (((h.x - plot.min.x) / plot.width()) * (n - 1.0)).round().clamp(0.0, n - 1.0) as usize;
        if let Some(d) = pts.get(i) {
            p.line_segment([Pos2::new(x(i), plot.min.y), Pos2::new(x(i), bars.max.y)], Stroke::new(1.0_f32, CHALK_DIM));
            resp.on_hover_text(format!(
                "{} : {} V – {} D\ncumulé {:.0} % · 20 dernières {:.0} %",
                d.day.format("%d/%m/%Y"),
                d.wins,
                d.losses,
                d.cumulative * 100.0,
                d.rolling * 100.0
            ));
        }
    }
}

/// Winrate contre chaque classe (barres triées par nombre de parties).
pub fn class_bars(ui: &mut egui::Ui, stats: &[Stat], lang: ardoise::cards::Lang) {
    for s in stats {
        let class: i32 = s.label.parse().unwrap_or(0);
        winrate_bar(
            ui,
            ardoise::cards::class_name(class, lang),
            s,
            rgb(ardoise::cards::class_color(class)),
        );
    }
}

// ------------------------------------------------------------------ panneaux fusionnés (0.16)

/// Fond des panneaux (listes fusionnées) et leur liseré.
pub const PANEL_BG: Color32 = Color32::from_rgb(20, 23, 29);
pub const PANEL_EDGE: Color32 = Color32::from_rgb(64, 70, 82);
pub const PANEL_SOFT: Color32 = Color32::from_rgb(33, 37, 45);
/// Presque noir : le noir pur est la couleur clé transparente des overlays sous Windows.
pub const INK: Color32 = Color32::from_rgb(4, 4, 6);

/// Texte à contour (même rendu que les noms des lignes de deck).
#[allow(clippy::too_many_arguments)]
pub fn text_o(
    p: &egui::Painter,
    pos: Pos2,
    align: Align2,
    text: &str,
    size: f32,
    max_w: f32,
    color: Color32,
) {
    outlined_text(p, pos, align, text, size, max_w, color, false);
}

pub fn text_o_bold(
    p: &egui::Painter,
    pos: Pos2,
    align: Align2,
    text: &str,
    size: f32,
    max_w: f32,
    color: Color32,
) {
    outlined_text(p, pos, align, text, size, max_w, color, false);
}

/// En-tête de panneau : bande de couleur de classe en dégradé, titre à contour, sous-titre,
/// pastille de tour. `extra` : ligne supplémentaire dessinée dans l'en-tête (chrono).
pub fn panel_header(
    ui: &mut egui::Ui,
    title: &str,
    subtitle: &str,
    turn: Option<u32>,
    color: Color32,
    st: &RowStyle,
) -> Rect {
    let s = st.scale;
    let h = 46.0 * s;
    let (rect, _) = ui.allocate_exact_size(egui::vec2(ui.available_width(), h), Sense::hover());
    let p = ui.painter();
    let a = st.opacity.max(0.9);
    // dégradé couleur de classe → fond du panneau
    let c = |x: Color32, al: f32| with_alpha(x, al);
    let r_top = Rect::from_min_max(rect.min, Pos2::new(rect.max.x, rect.min.y + 4.0 * s));
    p.rect_filled(r_top, egui::CornerRadius { nw: 7, ne: 7, sw: 0, se: 0 }, color);
    let body = Rect::from_min_max(Pos2::new(rect.min.x, r_top.max.y), rect.max);
    let mut m = Mesh::default();
    let dark = Color32::from_rgb(
        (color.r() as f32 * 0.32) as u8 + 8,
        (color.g() as f32 * 0.32) as u8 + 8,
        (color.b() as f32 * 0.32) as u8 + 10,
    );
    m.colored_vertex(body.left_top(), c(dark, a));
    m.colored_vertex(body.right_top(), c(PANEL_BG, a));
    m.colored_vertex(body.right_bottom(), c(PANEL_BG, a));
    m.colored_vertex(body.left_bottom(), c(dark, a));
    m.add_triangle(0, 1, 2);
    m.add_triangle(0, 2, 3);
    p.add(egui::Shape::mesh(m));
    let right_w = if turn.is_some() { 44.0 * s } else { 0.0 };
    let tw = rect.width() - right_w - 16.0 * s;
    outlined_text(
        p,
        Pos2::new(rect.min.x + 9.0 * s, rect.min.y + 18.0 * s),
        Align2::LEFT_CENTER,
        title,
        16.5 * s,
        tw,
        Color32::WHITE,
        false,
    );
    p.with_clip_rect(Rect::from_min_max(rect.min, Pos2::new(rect.max.x - right_w, rect.max.y)))
        .text(
            Pos2::new(rect.min.x + 9.0 * s, rect.min.y + 35.0 * s),
            Align2::LEFT_CENTER,
            subtitle,
            FontId::proportional(12.5 * s),
            Color32::from_rgb(196, 198, 196),
        );
    if let Some(t) = turn {
        let cpos = Pos2::new(rect.max.x - 22.0 * s, rect.min.y + 25.0 * s);
        p.circle_filled(cpos, 16.0 * s, with_alpha(INK, 0.85));
        p.circle_stroke(cpos, 16.0 * s, Stroke::new(1.5_f32, with_alpha(color, 0.9)));
        p.text(
            Pos2::new(cpos.x, cpos.y - 7.0 * s),
            Align2::CENTER_CENTER,
            "TOUR",
            FontId::proportional(7.5 * s),
            CHALK_DIM,
        );
        p.text(
            Pos2::new(cpos.x, cpos.y + 4.5 * s),
            Align2::CENTER_CENTER,
            t.to_string(),
            FontId::proportional(15.0 * s),
            ACCENT,
        );
    }
    rect
}

/// Titre de section : petites capitales dorées et filet jusqu'au bord, valeur à droite.
pub fn section_head(ui: &mut egui::Ui, text: &str, right: Option<&str>, st: &RowStyle) {
    let s = st.scale;
    let h = 21.0 * s;
    let (rect, _) = ui.allocate_exact_size(egui::vec2(ui.available_width(), h), Sense::hover());
    let p = ui.painter();
    let y = rect.center().y + 1.0 * s;
    let g = p.layout_no_wrap(text.to_uppercase(), FontId::proportional(11.5 * s), ACCENT);
    let tw = g.size().x;
    p.galley(Pos2::new(rect.min.x + 7.0 * s, y - g.size().y / 2.0), g, ACCENT);
    let mut line_end = rect.max.x - 6.0 * s;
    if let Some(r) = right {
        let g = p.layout_no_wrap(r.to_string(), FontId::proportional(11.5 * s), CHALK_DIM);
        line_end -= g.size().x + 6.0 * s;
        p.galley(Pos2::new(rect.max.x - 6.0 * s - g.size().x, y - g.size().y / 2.0), g, CHALK_DIM);
    }
    let x0 = rect.min.x + 7.0 * s + tw + 6.0 * s;
    if line_end > x0 {
        p.line_segment(
            [Pos2::new(x0, y), Pos2::new(line_end, y)],
            Stroke::new(1.0_f32, with_alpha(ACCENT, 0.35)),
        );
    }
}

/// Ligne d'information lisible : texte à gauche, valeur à droite (couleur au choix).
pub fn info_row(ui: &mut egui::Ui, left: &str, right: &str, left_c: Color32, right_c: Color32, st: &RowStyle) {
    let s = st.scale;
    let h = 22.0 * s;
    let (rect, _) = ui.allocate_exact_size(egui::vec2(ui.available_width(), h), Sense::hover());
    let p = ui.painter();
    let rg = p.layout_no_wrap(right.to_string(), FontId::proportional(13.5 * s), right_c);
    let rw = rg.size().x;
    p.galley(
        Pos2::new(rect.max.x - 8.0 * s - rw, rect.center().y - rg.size().y / 2.0),
        rg,
        right_c,
    );
    p.with_clip_rect(Rect::from_min_max(rect.min, Pos2::new(rect.max.x - rw - 12.0 * s, rect.max.y)))
        .text(
            Pos2::new(rect.min.x + 8.0 * s, rect.center().y),
            Align2::LEFT_CENTER,
            left,
            FontId::proportional(13.5 * s),
            left_c,
        );
}

/// Pastilles de compteurs (libellé discret au-dessus, valeur bien visible).
pub fn chip_row(ui: &mut egui::Ui, items: &[(&str, String, Color32)], st: &RowStyle) {
    if items.is_empty() {
        return;
    }
    let s = st.scale;
    let h = 36.0 * s;
    let (rect, _) = ui.allocate_exact_size(egui::vec2(ui.available_width(), h), Sense::hover());
    let p = ui.painter();
    let n = items.len() as f32;
    let gap = 4.0 * s;
    let w = (rect.width() - 8.0 * s - gap * (n - 1.0)) / n;
    for (i, (label, value, col)) in items.iter().enumerate() {
        let r = Rect::from_min_size(
            Pos2::new(rect.min.x + 4.0 * s + i as f32 * (w + gap), rect.min.y + 2.0 * s),
            egui::vec2(w, h - 4.0 * s),
        );
        p.rect_filled(r, 5.0 * s, with_alpha(PANEL_SOFT, st.opacity.max(0.92)));
        p.rect_stroke(r, 5.0 * s, Stroke::new(1.0_f32, with_alpha(PANEL_EDGE, 0.7)), egui::StrokeKind::Inside);
        p.text(
            Pos2::new(r.center().x, r.min.y + 9.0 * s),
            Align2::CENTER_CENTER,
            label.to_uppercase(),
            FontId::proportional(8.5 * s),
            CHALK_DIM,
        );
        outlined_text(
            p,
            Pos2::new(r.center().x, r.min.y + 22.0 * s),
            Align2::CENTER_CENTER,
            value,
            16.0 * s,
            w - 4.0 * s,
            *col,
            false,
        );
    }
}


/// Petite ligne à puce (capacité de C'Thun, candidat de Secret…). Renvoie sa zone.
pub fn bullet_row(
    ui: &mut egui::Ui,
    text: &str,
    right: Option<(&str, Color32)>,
    dot: Option<bool>,
    dim: bool,
    strike: bool,
    st: &RowStyle,
) -> Rect {
    let s = st.scale;
    let h = 20.0 * s;
    let (rect, _) = ui.allocate_exact_size(egui::vec2(ui.available_width(), h), Sense::hover());
    let p = ui.painter();
    let mut x = rect.min.x + 10.0 * s;
    if let Some(done) = dot {
        let c = Pos2::new(x + 2.0 * s, rect.center().y);
        if done {
            p.circle_filled(c, 4.5 * s, win());
        } else {
            p.circle_stroke(c, 4.5 * s, Stroke::new(1.2_f32, CHALK_DIM));
        }
        x += 12.0 * s;
    }
    let col = if dim { CHALK_DIM } else { CHALK };
    let mut right_w = 0.0;
    if let Some((r, rc)) = right {
        let g = p.layout_no_wrap(r.to_string(), FontId::proportional(12.0 * s), rc);
        right_w = g.size().x + 8.0 * s;
        p.galley(Pos2::new(rect.max.x - 8.0 * s - g.size().x, rect.center().y - g.size().y / 2.0), g, rc);
    }
    let g = p.layout_no_wrap(text.to_string(), FontId::proportional(13.0 * s), col);
    let gw = g.size().x.min(rect.max.x - right_w - x - 4.0 * s);
    let pos = Pos2::new(x, rect.center().y - g.size().y / 2.0);
    p.with_clip_rect(Rect::from_min_max(rect.min, Pos2::new(rect.max.x - right_w, rect.max.y)))
        .galley(pos, g, col);
    if strike {
        p.line_segment(
            [Pos2::new(x, rect.center().y), Pos2::new(x + gw, rect.center().y)],
            Stroke::new(1.0_f32, CHALK_DIM),
        );
    }
    rect
}

/// Texte d'information sur plusieurs lignes si besoin (au lieu d'être coupé).
pub fn note_row(ui: &mut egui::Ui, text: &str, color: Color32, st: &RowStyle) {
    let s = st.scale;
    let w = ui.available_width();
    let g = ui.painter().layout(text.to_string(), FontId::proportional(13.0 * s), color, w - 16.0 * s);
    let h = g.size().y + 8.0 * s;
    let (rect, _) = ui.allocate_exact_size(egui::vec2(w, h), Sense::hover());
    ui.painter().galley(Pos2::new(rect.min.x + 8.0 * s, rect.min.y + 4.0 * s), g, color);
}
