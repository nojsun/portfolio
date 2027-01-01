//! The pages: home, and one for each project at `<section>/<slug>/`.

use crate::{
    Made, Res, gallery, model,
    plan::{self, Dict, Drawing},
    version,
};
use serde::{Deserialize, de::DeserializeOwned};
use std::{collections::BTreeMap, fmt::Write, fs, io::Write as _};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Lang {
    Es,
    En,
}

use Lang::{En, Es};

impl Lang {
    fn code(self) -> &'static str {
        if self == Es { "es" } else { "en" }
    }
    /// The folder of this language in the site.
    fn prefix(self) -> &'static str {
        if self == Es { "" } else { "en/" }
    }
    fn pick(self, es: &'static str, en: &'static str) -> &'static str {
        if self == Es { es } else { en }
    }
}

/// One string for both languages, or one for each.
#[derive(Deserialize, Clone, Debug)]
#[serde(untagged)]
enum Text {
    Same(String),
    Each { es: String, en: String },
}

impl Text {
    fn raw(&self, l: Lang) -> &str {
        match (self, l) {
            (Text::Same(s), _) | (Text::Each { es: s, .. }, Es) | (Text::Each { en: s, .. }, En) => s,
        }
    }
    /// Escaped for HTML.
    fn get(&self, l: Lang) -> String {
        esc(self.raw(l))
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Site {
    name: String,
    role: Text,
    description: Text,
    links: Vec<Link>,
    /// The building at the top of the home page: a model's name, or "pavilion".
    cover: String,
    /// What it shows, for people who can't see it.
    cover_label: Text,
    /// A link under the heading of a section on the home page.
    #[serde(default)]
    section_links: BTreeMap<Section, Link>,
}

#[derive(Deserialize)]
struct Link {
    label: Text,
    url: String,
}

/// The page "My experience", from `content/experience.toml`.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Experience {
    summary: Text,
    jobs: Vec<Stay>,
    /// Shown once there are some.
    #[serde(default)]
    projects: Vec<Stay>,
    studies: Vec<Stay>,
    skills: Vec<Fact>,
}

/// A job, a project or a degree.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Stay {
    place: Text,
    role: Option<Text>,
    #[serde(rename = "where")]
    at: Option<Text>,
    when: Option<Text>,
    url: Option<String>,
    #[serde(default)]
    did: Vec<Text>,
}

const EXPERIENCE: &str = "experience/";

#[derive(Deserialize, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
#[serde(rename_all = "lowercase")]
enum Section {
    Architecture,
    Design,
    Modelling,
}

const SECTIONS: [Section; 3] = [Section::Architecture, Section::Design, Section::Modelling];

impl Section {
    fn id(self) -> &'static str {
        match self {
            Section::Architecture => "architecture",
            Section::Design => "design",
            Section::Modelling => "modelling",
        }
    }
    fn name(self, l: Lang) -> &'static str {
        match self {
            Section::Architecture => l.pick("Arquitectura", "Architecture"),
            Section::Design => l.pick("Diseño", "Design"),
            Section::Modelling => l.pick("Modelado 3D", "3D modelling"),
        }
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Project {
    /// The file's name, which is also the page's address.
    #[serde(skip)]
    slug: String,
    section: Section,
    #[serde(default)]
    order: u32,
    title: Text,
    year: Option<String>,
    kind: Option<Text>,
    summary: Option<Text>,
    body: Option<Text>,
    #[serde(default)]
    facts: Vec<Fact>,
    /// A building in `content/plans/`.
    plan: Option<String>,
    #[serde(default)]
    pieces: Vec<Piece>,
    /// Plans and elevations that come as pictures on white.
    #[serde(default)]
    drawings: Vec<Piece>,
    /// Structure and services: wide sheets with small words, each one folded.
    #[serde(default)]
    technical: Vec<Piece>,
    /// A YouTube video: the letters after `v=` in its address.
    video: Option<String>,
    /// A whole building, `content/models/<name>.bin`, made by `--import`.
    building: Option<String>,
    /// How high its lowest cut is, in metres.
    #[serde(default = "table")]
    lowest_cut: f64,
    /// Whether the model brings a piece of city, which needs a wider view.
    #[serde(default)]
    city: bool,
    /// A 3D model, `content/models/<name>.obj`.
    model: Option<String>,
    /// Its picture for the home page, a path in `static/`.
    cover: Option<Cover>,
}

#[derive(Deserialize)]
#[serde(from = "String")]
struct Cover {
    image: String,
    size: (usize, usize),
}

impl From<String> for Cover {
    fn from(image: String) -> Self {
        Cover { image, size: (0, 0) }
    }
}

fn table() -> f64 {
    0.5
}

#[derive(Deserialize)]
struct Fact {
    label: Text,
    value: Text,
    url: Option<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Piece {
    /// A path in `static/`.
    image: String,
    /// Its size in pixels, read from the file.
    #[serde(skip)]
    size: (usize, usize),
    title: Text,
    note: Option<Text>,
    year: Option<String>,
    /// The discipline a technical sheet is folded under.
    group: Option<Text>,
}

impl Project {
    fn path(&self) -> String {
        format!("{}/{}/", self.section.id(), self.slug)
    }
}

fn read<T: DeserializeOwned>(path: &str) -> Res<T> {
    let text = fs::read_to_string(path).map_err(|e| format!("{path}: {e}"))?;
    Ok(toml::from_str(&text).map_err(|e| format!("{path}: {e}"))?)
}

fn projects() -> Res<Vec<Project>> {
    let mut all = Vec::new();
    for entry in fs::read_dir("content/projects")? {
        let path = entry?.path();
        let (Some(path), Some(slug)) = (path.to_str(), path.file_stem().and_then(|s| s.to_str())) else { continue };
        if !path.ends_with(".toml") {
            continue;
        }
        if !slug.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-') {
            return Err(format!("{path}: file names use only a-z, 0-9 and -").into());
        }
        let mut p: Project = read(path)?;
        if p.video.iter().any(|v| v.is_empty() || !v.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')) {
            return Err(format!("{path}: video is only the letters after v= in the address").into());
        }
        p.slug = slug.into();
        let cover = p.cover.iter_mut().map(|c| (&c.image, &mut c.size));
        for (image, size) in p.pieces.iter_mut().chain(&mut p.drawings).chain(&mut p.technical).map(|q| (&q.image, &mut q.size)).chain(cover) {
            let file = format!("static/{image}");
            let s = imagesize::size(&file).map_err(|e| format!("{path}: {file}: {e}"))?;
            *size = (s.width, s.height);
        }
        all.push(p);
    }
    all.sort_by(|a, b| (a.section, a.order, &a.slug).cmp(&(b.section, b.order, &b.slug)));
    Ok(all)
}

fn building(name: &str) -> Res<Vec<u8>> {
    let file = format!("content/models/{name}.bin");
    fs::read(&file).map_err(|e| format!("{file}: {e}").into())
}

/// Models travel compressed; GitHub Pages would send them as they are.
fn pack(bytes: &[u8]) -> Res<Vec<u8>> {
    let mut z = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::best());
    z.write_all(&model::thread(bytes))?;
    Ok(z.finish()?)
}

fn esc(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
}

fn paragraphs(text: &str) -> String {
    text.split("\n\n").map(str::trim).filter(|p| !p.is_empty()).map(|p| format!("<p>{}</p>", esc(&p.replace('\n', " ")))).collect()
}

/// Everything a page needs besides its content.
struct Frame<'a> {
    site: &'a Site,
    lang: Lang,
    /// Path of the page inside its language, "" for the home page.
    path: &'a str,
    /// The sections that have a project.
    sections: &'a [Section],
    made: &'a Made,
}

impl Frame<'_> {
    /// From this page back to the site's root.
    fn up(&self) -> String {
        "../".repeat(self.path.matches('/').count() + usize::from(self.lang == En))
    }
    /// To another page in the same language.
    fn to(&self, path: &str) -> String {
        let to = format!("{}{}{path}", self.up(), self.lang.prefix());
        if to.is_empty() { "./".into() } else { to }
    }
    /// To a file, with its version.
    fn file(&self, path: &str) -> String {
        let v = self.made.get(path).map(|b| version(b)).or_else(|| fs::read(format!("static/{path}")).ok().map(|b| version(&b)));
        format!("{}{path}?v={}", self.up(), v.unwrap_or_default())
    }

    fn page(&self, title: &str, description: &str, body: &str) -> String {
        let l = self.lang;
        let (site, up) = (self.site, self.up());
        let other = if l == Es { En } else { Es };
        let full = if title.is_empty() { format!("{} · {}", esc(&site.name), site.role.get(l)) } else { format!("{title} · {}", esc(&site.name)) };
        let switch = match format!("{up}{}{}", other.prefix(), self.path) {
            s if s.is_empty() => "./".into(),
            s => s,
        };
        let nav: String = self.sections.iter().map(|s| format!(r#"<a href="{}#{}">{}</a>"#, self.to(""), s.id(), s.name(l))).collect();
        let here = if self.path == EXPERIENCE { r#" aria-current="page""# } else { "" };
        let nav = format!(r#"{nav}<a href="{}"{here}>{}</a>"#, self.to(EXPERIENCE), my_experience(l));
        let links: String = site.links.iter().map(|k| format!(r#"<a href="{}" rel="me">{}</a>"#, esc(&k.url), k.label.get(l))).collect();
        format!(
            r##"<!DOCTYPE html>
<html lang="{lang}">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<title>{full}</title>
<meta name="description" content="{description}">
<meta name="theme-color" content="#FCFBF8">
<link rel="alternate" hreflang="{olang}" href="{switch}">
<link rel="icon" href="{icon}" type="image/svg+xml">
<link rel="preload" href="{f1}" as="font" type="font/woff2" crossorigin>
<link rel="stylesheet" href="{css}">
<script type="module" src="{js}"></script>
</head>
<body>
<a class="skip" href="#main">{skip}</a>
<header class="top">{mast}<nav>{nav}</nav><a class="lang" href="{switch}" hreflang="{olang}" lang="{olang}">{oname}</a></header>
<main id="main">{body}</main>
<footer><p class="name">{name}</p><p>{role}</p><nav>{links}</nav></footer>
</body>
</html>
"##,
            lang = l.code(),
            olang = other.code(),
            icon = self.file("icon.svg"),
            f1 = self.file("fonts/poiret-one.woff2"),
            css = self.file("style.css"),
            js = self.file("main.js"),
            skip = l.pick("Ir al contenido", "Skip to content"),
            // The home page has the name in its title already.
            mast = if self.path.is_empty() { format!("<p>{}</p>", site.role.get(l)) } else { format!(r#"<a class="name" href="{}">{}</a>"#, self.to(""), esc(&site.name)) },
            name = esc(&site.name),
            oname = other.pick("Español", "English"),
            role = site.role.get(l),
        )
    }

    /// A drawing: its washes lie over its ink. Phones scroll it sideways.
    fn sheet(&self, svg: &str, paint: &str, caption: &str) -> String {
        let cap = if caption.is_empty() { String::new() } else { format!("<figcaption>{caption}</figcaption>") };
        format!(r#"<figure class="scroll"><div class="sheet">{svg}<img src="{}" alt="" loading="lazy" decoding="async"></div>{cap}</figure>"#, self.file(paint))
    }

    /// Pictures in full rows; `ideals` as in `gallery::styles`.
    fn gallery(&self, pieces: &[Piece], ideals: [f64; 3], captions: bool) -> String {
        let l = self.lang;
        let ratios: Vec<f64> = pieces.iter().map(|q| q.size.0 as f64 / q.size.1 as f64).collect();
        let mut b = String::from(r#"<div class="gallery">"#);
        for (q, style) in pieces.iter().zip(gallery::styles(&ratios, ideals)) {
            let title = q.title.get(l);
            let picture = |alt: &str| format!(r#"<img src="{}" width="{}" height="{}" alt="{alt}" loading="lazy" decoding="async">"#, self.file(&q.image), q.size.0, q.size.1);
            if captions {
                let notes: String = q.year.iter().map(|y| esc(y)).chain(q.note.iter().map(|n| n.get(l))).map(|t| format!("<p>{t}</p>")).collect();
                let _ = write!(b, r#"<figure style="{style}">{}<figcaption><h2>{title}</h2>{notes}</figcaption></figure>"#, picture(&title));
            } else {
                let _ = write!(b, r#"<div style="{style}">{}</div>"#, picture(""));
            }
        }
        b + "</div>"
    }

    /// The canvas that `painter.js` draws a model on.
    fn stage(&self, model: &str, label: &str, extra: &str) -> String {
        format!(r#"<canvas class="stage" data-model="{}" {extra} tabindex="0" role="img" aria-label="{label}"></canvas>"#, self.file(model))
    }
}

/// The drawings of one building in one language, and where its washes are.
struct Sheets {
    plans: Vec<(String, String, String)>,
    section: (String, String),
    elevation: (String, String),
    schedule: String,
}

fn sheets(slug: &str, plan: &plan::Plan, l: Lang, made: &mut Made) -> Res<Sheets> {
    let d = Dict::load(l == En)?;
    let mut keep = |name: String, x: Drawing| -> Res<(String, String)> {
        let path = format!("drawings/{slug}-{name}.jpg");
        // The washes hold no words, so both languages share them.
        if !made.contains_key(&path) {
            made.insert(path.clone(), x.paint.jpeg()?);
        }
        Ok((x.svg, path))
    };
    let mut plans = Vec::new();
    for i in 0..plan::levels(plan) {
        let (svg, paint) = keep(format!("plan-{i}"), plan::draw(plan, i, &d))?;
        plans.push((plan::level_name(plan, i, &d), svg, paint));
    }
    let [section, elevation]: [Drawing; 2] = plan::view::all(plan, &d).try_into().map_err(|_| "two views")?;
    Ok(Sheets { plans, section: keep("section".into(), section)?, elevation: keep("elevation".into(), elevation)?, schedule: plan::schedule(plan, &d) })
}

pub fn write(made: &mut Made) -> Res<()> {
    let site: Site = read("content/site.toml")?;
    let all = projects()?;
    let cover = if site.cover == "pavilion" { model::pavilion().to_bytes() } else { building(&format!("{}-outside", site.cover))? };
    made.insert("models/cover.bin".into(), pack(&cover)?);

    let mut plans = BTreeMap::new();
    for p in &all {
        if let Some(name) = &p.plan {
            let plan = plan::load(name)?;
            made.insert(format!("models/{}.bin", p.slug), pack(&plan::solid::build(&plan).to_bytes())?);
            plans.insert(&p.slug, plan);
        }
        if let Some(name) = &p.building {
            made.insert(format!("models/{}.bin", p.slug), pack(&building(name)?)?);
        }
        if let Some(name) = &p.model {
            let file = format!("content/models/{name}.obj");
            let mesh = fs::read_to_string(&file).map_err(Into::into).and_then(|t| model::obj(&t)).map_err(|e| format!("{file}: {e}"))?;
            made.insert(format!("models/{}.bin", p.slug), pack(&mesh.to_bytes())?);
        }
    }
    let sections: Vec<Section> = SECTIONS.into_iter().filter(|s| all.iter().any(|p| p.section == *s)).collect();
    let past: Experience = read("content/experience.toml")?;
    let mut pages = Vec::new();
    for l in [Es, En] {
        let mut drawn = BTreeMap::new();
        for p in &all {
            if let Some(plan) = plans.get(&p.slug) {
                drawn.insert(p.slug.as_str(), sheets(&p.slug, plan, l, made)?);
            }
        }
        for p in &all {
            let path = p.path();
            let f = Frame { site: &site, lang: l, path: &path, sections: &sections, made };
            pages.push((format!("{}{path}index.html", l.prefix()), project(&f, p, drawn.get(p.slug.as_str()))));
        }
        let f = Frame { site: &site, lang: l, path: EXPERIENCE, sections: &sections, made };
        pages.push((format!("{}{EXPERIENCE}index.html", l.prefix()), experience(&f, &past)));
        let f = Frame { site: &site, lang: l, path: "", sections: &sections, made };
        pages.push((format!("{}index.html", l.prefix()), home(&f, &all, &drawn)));
    }
    made.extend(pages.into_iter().map(|(path, html)| (path, html.into_bytes())));
    Ok(())
}

fn home(f: &Frame, all: &[Project], drawn: &BTreeMap<&str, Sheets>) -> String {
    let l = f.lang;
    let name = esc(&f.site.name).replacen(' ', "<br>", 1);
    let mut b = format!(
        r#"<section class="hero">{}<h1>{name}</h1><p class="invite"><span class="mouse">{}</span><span class="touch">{}</span></p><p class="hint mouse">{}</p></section>"#,
        f.stage(
            "models/cover.bin",
            &f.site.cover_label.get(l),
            r#"data-scene="hero""#
        ),
        l.pick("Haz clic en el modelo para moverlo", "Click model to move around"),
        l.pick("Toca el modelo para moverlo", "Tap model to move around"),
        l.pick("Mueve el ratón para pintar.", "Move the mouse to paint."),
    );
    for &s in f.sections {
        let _ = write!(b, r#"<section class="band" id="{}"><h2>{}</h2>"#, s.id(), s.name(l));
        if let Some(k) = f.site.section_links.get(&s) {
            let _ = write!(b, r#"<p class="follow"><a href="{}">{}</a></p>"#, esc(&k.url), k.label.get(l));
        }
        for p in all.iter().filter(|p| p.section == s) {
            let cover = p.cover.as_ref().map(|c| format!(r#"<img class="cover" src="{}" width="{}" height="{}" alt="" loading="lazy" decoding="async">"#, f.file(&c.image), c.size.0, c.size.1));
            let picture = match (drawn.get(p.slug.as_str()), p.pieces.first()) {
                _ if cover.is_some() => cover.unwrap_or_default(),
                (Some(d), _) => f.sheet(&d.elevation.0, &d.elevation.1, ""),
                (_, Some(_)) => {
                    f.gallery(&p.pieces[..p.pieces.len().min(4)], [4.0, 4.0, 1.8], false)
                }
                _ => String::new(),
            };
            let line = p.kind.iter().chain(&p.summary).map(|t| format!("<p>{}</p>", t.get(l))).collect::<String>();
            let soon = if is_empty(p) { format!("<p>{}</p>", soon(l)) } else { String::new() };
            let _ = write!(b, r#"<article class="work"><a href="{}">{picture}<h3>{}</h3></a>{line}{soon}</article>"#, f.to(&p.path()), p.title.get(l));
        }
        b.push_str("</section>");
    }
    f.page("", &f.site.description.get(l), &b)
}

fn my_experience(l: Lang) -> &'static str {
    l.pick("Mi experiencia", "My experience")
}

fn experience(f: &Frame, e: &Experience) -> String {
    let l = f.lang;
    let mut b = format!(r#"<div class="band head"><h1>{}</h1></div>"#, my_experience(l));
    for (name, stays) in [(l.pick("Trabajo", "Work"), &e.jobs), (l.pick("Proyectos", "Projects"), &e.projects), (l.pick("Estudios", "Education"), &e.studies)] {
        if stays.is_empty() {
            continue;
        }
        let _ = write!(b, r#"<section class="band past"><h2>{name}</h2>"#);
        for s in stays {
            let place = s.url.as_ref().map_or_else(|| s.place.get(l), |u| format!(r#"<a href="{}">{}</a>"#, esc(u), s.place.get(l)));
            let side: String = s.when.iter().chain(&s.at).map(|t| format!("<p>{}</p>", t.get(l))).collect();
            let role = s.role.as_ref().map_or(String::new(), |t| format!(r#"<p class="role">{}</p>"#, t.get(l)));
            let did: String = s.did.iter().map(|t| format!("<li>{}</li>", t.get(l))).collect();
            let did = if did.is_empty() { did } else { format!("<ul>{did}</ul>") };
            let _ = write!(b, "<article><div>{side}</div><div><h3>{place}</h3>{role}{did}</div></article>");
        }
        b.push_str("</section>");
    }
    let skills: String = e.skills.iter().map(|x| format!("<div><dt>{}</dt><dd>{}</dd></div>", x.label.get(l), x.value.get(l))).collect();
    let _ = write!(b, r#"<section class="band past"><h2>{}</h2><dl>{skills}</dl></section>"#, l.pick("Herramientas e idiomas", "Tools and languages"));
    f.page(my_experience(l), &e.summary.get(l), &b)
}

fn is_empty(p: &Project) -> bool {
    p.plan.is_none() && p.pieces.is_empty() && p.model.is_none() && p.building.is_none()
}

fn soon(l: Lang) -> &'static str {
    l.pick("En preparación.", "In preparation.")
}

/// What to see around a building that brings its city.
fn views(l: Lang) -> String {
    let names = [l.pick("Edificio", "Building"), l.pick("Calles y parques", "Streets and parks"), l.pick("Ciudad", "City")];
    let buttons: String = names.iter().enumerate().map(|(i, n)| format!(r#"<button type="button" data-view="{i}" aria-pressed="{}">{n}</button>"#, i == 0)).collect();
    format!(r#"<div class="views" role="group" aria-label="{}">{buttons}</div>"#, l.pick("Qué mostrar", "What to show"))
}

fn project(f: &Frame, p: &Project, drawn: Option<&Sheets>) -> String {
    let l = f.lang;
    let title = p.title.get(l);
    let kind = p.kind.iter().map(|k| k.get(l)).chain(p.year.iter().map(|y| esc(y))).collect::<Vec<_>>().join(", ");
    let mut b = format!(r#"<div class="band head"><p><a href="{}#{}">{}</a></p><h1>{title}</h1>"#, f.to(""), p.section.id(), p.section.name(l));
    if !kind.is_empty() {
        let _ = write!(b, "<p>{kind}</p>");
    }
    b.push_str("</div>");
    let solid = drawn.is_some() || p.building.is_some();
    if solid || p.model.is_some() {
        // Buildings can be cut open; other things only turn.
        let (scene, cut) = if solid {
            (format!(r#"data-cut="cut" data-low="{}"{}"#, p.lowest_cut, if p.city { r#" data-scene="city""# } else { "" }), format!(r#"<label for="cut">{}</label><input id="cut" type="range" min="0" max="100" value="100">"#, l.pick("Altura de corte", "Cut height")) + &if p.city { views(l) } else { String::new() })
        } else {
            (r#"data-scene="thing""#.into(), String::new())
        };
        let _ = write!(
            b,
            r#"<section class="model">{}<div class="tools">{cut}<p>{}</p></div><p class="fail" hidden>{}</p></section>"#,
            f.stage(&format!("models/{}.bin", p.slug), &format!("{} {title}", l.pick("Modelo 3D de", "3D model of")), &scene),
            l.pick("Arrastra el modelo para girarlo.", "Drag the model to turn it."),
            l.pick("Este navegador no pudo abrir el modelo 3D.", "This browser could not open the 3D model."),
        );
    }
    let facts: String = p
        .facts
        .iter()
        .map(|x| {
            let value = x.url.as_ref().map_or_else(|| x.value.get(l), |u| format!(r#"<a href="{}">{}</a>"#, esc(u), x.value.get(l)));
            format!("<div><dt>{}</dt><dd>{value}</dd></div>", x.label.get(l))
        })
        .collect();
    let body = p.body.as_ref().map_or(String::new(), |t| paragraphs(t.raw(l)));
    if !body.is_empty() || !facts.is_empty() {
        let _ = write!(b, r#"<section class="band text"><div>{body}</div><dl>{facts}</dl></section>"#);
    }
    if let Some(d) = drawn {
        let _ = write!(b, r#"<section class="band drawings"><h2>{}</h2>"#, l.pick("Planos", "Drawings"));
        for (name, svg, paint) in &d.plans {
            b.push_str(&f.sheet(svg, paint, name));
        }
        let assumed = l.pick(
            "Los planos fijan 3.00 m de piso a piso; las demás alturas son supuestas.",
            "The plans set 3.00 m from floor to floor; the other heights are assumed.",
        );
        b.push_str(&f.sheet(&d.section.0, &d.section.1, l.pick("Corte A–A", "Section A–A")));
        b.push_str(&f.sheet(&d.elevation.0, &d.elevation.1, &format!("{}. {assumed}", l.pick("Alzado a la calle", "Street elevation"))));
        let _ = write!(b, r#"</section><section class="band areas"><h2>{}</h2>{}</section>"#, l.pick("Superficies", "Areas"), d.schedule);
    }
    if let Some(id) = &p.video {
        // YouTube loads only once someone asks for it; main.js swaps it in.
        let poster = p.pieces.first().map(|q| format!(r#"<img src="{}" width="{}" height="{}" alt="" loading="lazy" decoding="async">"#, f.file(&q.image), q.size.0, q.size.1));
        let _ = write!(
            b,
            r#"<section class="band pieces"><a class="video" href="https://www.youtube.com/watch?v={id}" data-video="{id}" data-title="{title}">{}<span>{}</span></a></section>"#,
            poster.unwrap_or_default(),
            l.pick("Ver el video", "Watch the video"),
        );
    }
    if !p.pieces.is_empty() {
        // Many pictures go in pairs, or the page would never end.
        let ideals = if p.pieces.len() > 6 { [3.6, 3.6, 1.0] } else { [2.0, 1.8, 1.0] };
        let _ = write!(b, r#"<section class="band pieces">{}</section>"#, f.gallery(&p.pieces, ideals, true));
    }
    if !p.drawings.is_empty() {
        let _ = write!(b, r#"<section class="band drawings"><h2>{}</h2>"#, l.pick("Planos", "Drawings"));
        if p.drawings.iter().any(grows) {
            let _ = write!(b, "<p>{}</p>", l.pick("Toca un plano para ampliarlo.", "The plans are labelled in Spanish. Tap one to enlarge it."));
        }
        for q in &p.drawings {
            let t = q.title.get(l);
            // Plans have words to read, so phones scroll them; a long elevation or a tall section reads whole.
            let scroll = reads(q);
            // A plan with every measure written on it grows when it is tapped.
            let (open, close) = if grows(q) {
                (format!(r#"<button class="sheet flat" type="button" aria-pressed="false" aria-label="{}: {t}">"#, l.pick("Ampliar", "Enlarge")), "</button>")
            } else {
                (r#"<div class="sheet flat">"#.to_string(), "</div>")
            };
            let _ = write!(
                b,
                r#"<figure{}>{open}<img src="{}" width="{}" height="{}" alt="{t}" loading="lazy" decoding="async">{close}<figcaption>{t}</figcaption></figure>"#,
                if scroll { r#" class="scroll""# } else { "" },
                f.file(&q.image),
                q.size.0,
                q.size.1
            );
        }
        b.push_str("</section>");
    }
    if !p.technical.is_empty() {
        let _ = write!(
            b,
            r#"<section class="band technical"><h2>{}</h2><p>{}</p>"#,
            l.pick("Planos técnicos", "Technical drawings"),
            l.pick("Preliminares, no aptos para construcción. Toca una lámina para ampliarla.", "Preliminary, not for construction, and labelled in Spanish. Tap a sheet to enlarge it."),
        );
        let mut open = String::new();
        for q in &p.technical {
            let t = q.title.get(l);
            let group = q.group.as_ref().map_or_else(String::new, |g| g.get(l));
            if group != open {
                if !open.is_empty() {
                    b.push_str("</details>");
                }
                if !group.is_empty() {
                    let n = p.technical.iter().filter(|o| o.group.as_ref().is_some_and(|g| g.get(l) == group)).count();
                    let _ = write!(b, r#"<details class="group"><summary>{group} ({n})</summary>"#);
                }
                open = group;
            }
            // A folded sheet is not downloaded until it is opened. Opened up, it takes its own full size.
            let _ = write!(
                b,
                r#"<details><summary>{t}</summary><div class="wide"><button class="sheet flat" style="--full:{}px" type="button" aria-pressed="false" aria-label="{}: {t}"><img src="{}" width="{}" height="{}" alt="" loading="lazy" decoding="async"></button></div></details>"#,
                q.size.0.max(2000),
                l.pick("Ampliar", "Enlarge"),
                f.file(&q.image),
                q.size.0,
                q.size.1
            );
        }
        if !open.is_empty() {
            b.push_str("</details>");
        }
        b.push_str("</section>");
    }
    if is_empty(p) {
        let _ = write!(b, r#"<section class="band"><p>{}</p></section>"#, soon(l));
    }
    let about = p.summary.as_ref().map_or_else(|| f.site.description.get(l), |s| s.get(l));
    f.page(&title, &about, &b)
}

/// Whether a drawing has words to read, so phones scroll it.
const fn reads(q: &Piece) -> bool {
    q.size.0 <= 2 * q.size.1 && q.size.1 <= q.size.0 * 5 / 4
}

/// Whether a plan is large enough to grow when it is tapped.
const fn grows(q: &Piece) -> bool {
    reads(q) && q.size.0 >= 1400
}

#[cfg(test)]
mod tests {
    use super::*;

    fn site() -> Made {
        let mut made = Made::new();
        write(&mut made).unwrap();
        made
    }

    #[test]
    fn pages_exist_in_both_languages_and_links_hold() {
        let made = site();
        let mut seen = 0;
        for (path, bytes) in made.iter().filter(|(p, _)| p.ends_with(".html")) {
            let html = std::str::from_utf8(bytes).unwrap();
            let dir = path.trim_end_matches("index.html");
            assert!(html.contains(if path.starts_with("en/") { r#"lang="en""# } else { r#"lang="es""# }));
            for at in [r#"href=""#, r#"src=""#, r#"data-model=""#] {
                for url in html.split(at).skip(1).filter_map(|s| s.split('"').next()) {
                    if url.contains("://") || url.starts_with('#') {
                        continue;
                    }
                    let mut to: Vec<&str> = dir.split('/').filter(|s| !s.is_empty()).collect();
                    let clean = url.split(['?', '#']).next().unwrap();
                    for s in clean.split('/') {
                        match s {
                            ".." => assert!(to.pop().is_some(), "{path}: {url} leaves the site"),
                            "" | "." => {}
                            s => to.push(s),
                        }
                    }
                    let mut to = to.join("/");
                    if clean.ends_with('/') || clean.is_empty() || to.is_empty() {
                        to = format!("{to}/index.html").trim_start_matches('/').into();
                    }
                    let real = made.contains_key(&to) || std::path::Path::new("static").join(&to).is_file();
                    assert!(real, "{path}: {url} points nowhere ({to})");
                    seen += 1;
                }
            }
        }
        assert!(seen > 40);
        for p in ["design/epigraphy/index.html", "en/design/epigraphy/index.html", "architecture/sak-najil/index.html", "en/architecture/oox-okom/index.html", "experience/index.html", "en/experience/index.html"] {
            assert!(made.contains_key(p), "{p}");
        }
    }

    #[test]
    fn private_details_stay_out() {
        for (path, bytes) in site().iter().filter(|(p, _)| p.ends_with(".html")) {
            let html = std::str::from_utf8(bytes).unwrap();
            for word in ["Calle ", "Lote", "FOS", "FOT", "@", "+52"] {
                assert!(!html.contains(word), "{path} shows {word}");
            }
        }
    }
}
