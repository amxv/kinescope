//! What is on a page as text, and the names of its places.
use crate::analyze::{Rect, TILE};
use crate::clip::{Element, Page};
use serde_json::Value;
use std::collections::HashMap;

/// A page at one moment, with every element that has a place in the picture.
pub struct Snapshot {
    at: f64,
    url: String,
    title: String,
    boxes: Vec<Box>,
}

struct Box {
    element: Element,
    x: f64,
    y: f64,
    w: f64,
    h: f64,
    /// Words outside of an element that is named by them.
    text: bool,
}

/// Roles that a click is meant for.
const CONTROLS: [&str; 18] = [
    "button",
    "checkbox",
    "combobox",
    "DisclosureTriangle",
    "gridcell",
    "link",
    "listbox",
    "menuitem",
    "menuitemcheckbox",
    "menuitemradio",
    "option",
    "radio",
    "searchbox",
    "slider",
    "spinbutton",
    "switch",
    "tab",
    "textbox",
];

/// Roles that say nothing about an element.
const PLAIN: [&str; 5] = ["", "generic", "none", "presentation", "StaticText"];

impl Snapshot {
    /// Joins the page's layout (`DOMSnapshot.captureSnapshot`) with its accessibility tree
    /// (`Accessibility.getFullAXTree`). `scale` is pixels of the video per point of the page.
    pub fn new(at: f64, layout: &Value, tree: &Value, scale: f64, w: usize, h: usize) -> Self {
        let strings = &layout["strings"];
        let text = |i: &Value| {
            i.as_i64()
                .and_then(|i| usize::try_from(i).ok())
                .and_then(|i| strings[i].as_str())
                .unwrap_or_default()
        };
        let page = &layout["documents"][0];
        let nodes = &page["nodes"];
        let named: HashMap<i64, (&str, String)> = tree["nodes"]
            .as_array()
            .into_iter()
            .flatten()
            .filter(|n| n["ignored"] != true)
            .filter_map(|n| {
                Some((
                    n["backendDOMNodeId"].as_i64()?,
                    (
                        n["role"]["value"].as_str().unwrap_or_default(),
                        short(n["name"]["value"].as_str().unwrap_or_default()),
                    ),
                ))
            })
            .collect();
        let (left, top) = (
            page["scrollOffsetX"].as_f64().unwrap_or(0.0),
            page["scrollOffsetY"].as_f64().unwrap_or(0.0),
        );
        let empty = vec![];
        let places = page["layout"]["nodeIndex"].as_array().unwrap_or(&empty);
        let mut boxes = vec![];
        let mut last = None;
        for (i, node) in places.iter().filter_map(Value::as_u64).enumerate() {
            let node = node as usize;
            let kind = nodes["nodeType"][node].as_i64();
            // An element can have several boxes, the first is its own. 9 is the page itself.
            if last.replace(node) == Some(node) || !matches!(kind, Some(1 | 3)) {
                continue;
            }
            let bounds = &page["layout"]["bounds"][i];
            let side = |i: usize| bounds[i].as_f64().unwrap_or(0.0) * scale;
            let (x, y) = (side(0) - left * scale, side(1) - top * scale);
            let Some(area) = visible(x, y, side(2), side(3), w, h) else {
                continue;
            };
            let known = |node: usize| {
                nodes["backendNodeId"][node]
                    .as_i64()
                    .and_then(|id| named.get(&id))
            };
            let (role, name) = known(node).cloned().unwrap_or_default();
            if kind == Some(3) {
                let parent = nodes["parentIndex"][node].as_u64().map(|p| p as usize);
                let said = parent
                    .and_then(known)
                    .is_some_and(|(_, n)| n.contains(name.trim_end_matches('…')));
                if name.is_empty() || said {
                    continue;
                }
            }
            let attributes = |wanted: &str| {
                nodes["attributes"][node]
                    .as_array()
                    .and_then(|a| {
                        a.as_chunks::<2>()
                            .0
                            .iter()
                            .find(|[key, _]| text(key) == wanted)
                    })
                    .map_or("", |[_, value]| text(value))
            };
            boxes.push(Box {
                element: Element {
                    role: if PLAIN.contains(&role) { "" } else { role }.to_owned(),
                    name,
                    selector: if kind == Some(3) {
                        String::new()
                    } else {
                        selector(
                            &text(&nodes["nodeName"][node]).to_lowercase(),
                            attributes("data-testid"),
                            attributes("id"),
                            attributes("class"),
                        )
                    },
                    area,
                },
                x,
                y,
                w: side(2),
                h: side(3),
                text: kind == Some(3),
            });
        }
        Self {
            at,
            url: text(&page["documentURL"]).to_owned(),
            title: text(&page["title"]).to_owned(),
            boxes,
        }
    }

    /// Without elements that say nothing.
    pub fn page(&self) -> Page {
        Page {
            at: self.at,
            url: self.url.clone(),
            title: self.title.clone(),
            elements: self
                .boxes
                .iter()
                .map(|b| &b.element)
                .filter(|e| !e.role.is_empty() || !e.name.is_empty())
                .cloned()
                .collect(),
        }
    }

    /// The element that fills this area best, and how well, from 0 to 1.
    fn filling(&self, area: Rect) -> Option<(f64, &Element)> {
        let size = |r: Rect| (r.w * r.h) as f64;
        let mut best: Option<(f64, &Element)> = None;
        for b in self.boxes.iter().filter(|b| !b.text) {
            let own = tiles(b.element.area);
            let both = own.common(area).map_or(0.0, size);
            let fit = both / (size(own) + size(area) - both);
            // Of boxes in the same place, the one that says the most, or else the inner one.
            let better = best.is_none_or(|(f, e)| {
                fit > f + 0.02 || (fit > f - 0.02 && weight(&b.element) >= weight(e))
            });
            if fit > 0.0 && better {
                best = Some((fit.max(best.map_or(0.0, |b| b.0)), &b.element));
            }
        }
        best
    }

    /// The smallest element around this area.
    fn around(&self, area: Rect) -> Option<&Element> {
        let size = |r: Rect| r.w * r.h;
        self.boxes
            .iter()
            .filter(|b| !b.text && !matches!(b.element.selector.as_str(), "html" | "body"))
            .filter(|b| {
                tiles(b.element.area)
                    .common(area)
                    .is_some_and(|c| size(c) * 10 >= size(area) * 9)
            })
            .min_by_key(|b| (size(b.element.area), std::cmp::Reverse(weight(&b.element))))
            .map(|b| &b.element)
    }

    /// What someone clicked at this point: the control, or else the closest thing with a name.
    fn at_point(&self, x: f64, y: f64) -> Option<&Element> {
        let mut under: Vec<_> = self
            .boxes
            .iter()
            .filter(|b| (b.x..b.x + b.w).contains(&x) && (b.y..b.y + b.h).contains(&y))
            .collect();
        under.sort_by(|a, b| (a.w * a.h).total_cmp(&(b.w * b.h)));
        let found = |test: &dyn Fn(&Element) -> bool| under.iter().find(|b| test(&b.element));
        found(&|e| CONTROLS.contains(&e.role.as_str()))
            .or_else(|| found(&|e| !e.name.is_empty()))
            .or(under.first())
            .map(|b| &b.element)
    }
}

/// What changed in this area between these times, by the page before and after.
pub fn place(pages: &[Snapshot], area: Rect, start: f64, end: f64) -> Option<String> {
    // An activity ends with the change that a snapshot is named after.
    let before = pages.iter().rfind(|p| p.at <= start);
    let after = pages.iter().find(|p| p.at >= end - 0.001);
    let near = [after, before].into_iter().flatten();
    let best = near
        .clone()
        .filter_map(|p| p.filling(area))
        .reduce(|a, b| if b.0 > a.0 + 0.02 { b } else { a });
    if let Some((fit, element)) = best
        && fit >= 0.5
    {
        return Some(element.to_string());
    }
    near.filter_map(|p| p.around(area))
        .min_by_key(|e| e.area.w * e.area.h)
        .map(|e| format!("inside {e}"))
}

/// What was clicked, by the page as it was before.
pub fn clicked(pages: &[Snapshot], at: f64, x: f64, y: f64) -> Option<String> {
    let page = pages.iter().rfind(|p| p.at <= at).or(pages.first())?;
    page.at_point(x, y).map(Element::to_string)
}

/// Whether this area is the thing at a point that was pressed, or a part of it.
pub fn is_pressed(pages: &[Snapshot], at: f64, x: f64, y: f64, area: Rect) -> bool {
    let within =
        |start: usize, length: usize, v: f64| (start as f64..(start + length) as f64).contains(&v);
    if within(area.x, area.w, x) && within(area.y, area.h, y) {
        return true;
    }
    let page = pages.iter().rfind(|p| p.at <= at).or(pages.first());
    page.and_then(|p| p.at_point(x, y))
        .is_some_and(|e| tiles(e.area).common(area) == Some(area))
}

fn weight(e: &Element) -> u8 {
    match (e.role.is_empty(), e.name.is_empty()) {
        (false, false) => 3,
        (false, true) => 2,
        (true, _) if e.selector.contains(['.', '#', '[']) => 1,
        _ => 0,
    }
}

fn short(text: &str) -> String {
    const MOST: usize = 80;
    let line = text.split_whitespace().collect::<Vec<_>>().join(" ");
    if line.chars().count() <= MOST {
        return line;
    }
    line.chars().take(MOST - 1).chain(['…']).collect()
}

/// The part of a box that the picture shows.
fn visible(x: f64, y: f64, w: f64, h: f64, width: usize, height: usize) -> Option<Rect> {
    let cut = |v: f64, most: usize| v.round().clamp(0.0, most as f64) as usize;
    let (x0, y0) = (cut(x, width), cut(y, height));
    let (x1, y1) = (cut(x + w, width), cut(y + h, height));
    (x1 > x0 && y1 > y0).then(|| Rect {
        x: x0,
        y: y0,
        w: x1 - x0,
        h: y1 - y0,
    })
}

/// Rounded out to whole tiles, as the areas of changes are.
fn tiles(r: Rect) -> Rect {
    let (x, y) = (r.x / TILE * TILE, r.y / TILE * TILE);
    Rect {
        x,
        y,
        w: (r.x + r.w).next_multiple_of(TILE) - x,
        h: (r.y + r.h).next_multiple_of(TILE) - y,
    }
}

/// Enough to find an element in the code, not a unique address.
fn selector(tag: &str, test: &str, id: &str, classes: &str) -> String {
    let plain = |s: &&str| {
        (1..=40).contains(&s.len())
            && s.chars()
                .all(|c| c.is_alphanumeric() || c == '-' || c == '_')
    };
    if let Some(test) = Some(test).filter(plain) {
        return format!("{tag}[data-testid={test}]");
    }
    if let Some(id) = Some(id).filter(plain) {
        return format!("{tag}#{id}");
    }
    let mut out = tag.to_owned();
    for class in classes.split_whitespace().filter(plain).take(2) {
        out.push('.');
        out.push_str(class);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    /// A page scrolled down by 700 with a button, and a fixed menu that is two boxes in one place.
    fn page(at: f64, menu: bool) -> Snapshot {
        let strings = [
            "https://example.com/",
            "Notes",
            "BODY",
            "DIV",
            "BUTTON",
            "class",
            "shell",
            "menu card wide",
            "id",
            "go",
            "#text",
        ];
        let mut layout = json!({
            "strings": strings,
            "documents": [{
                "documentURL": 0, "title": 1, "scrollOffsetX": 0, "scrollOffsetY": 700,
                "nodes": {
                    "nodeType": [9, 1, 1, 1, 1, 3, 3],
                    "nodeName": [-1, 2, 4, 3, 3, 10, 10],
                    "parentIndex": [-1, 0, 1, 1, 3, 2, 4],
                    "backendNodeId": [1, 2, 3, 4, 5, 6, 7],
                    "attributes": [[], [], [8, 9], [5, 6], [5, 7], [], []],
                },
                "layout": {
                    "nodeIndex": [0, 1, 2, 5, 3, 4, 6],
                    "bounds": [[0, 0, 800, 600], [0, 0, 800, 3000], [100, 900, 120, 40], [130, 910, 50, 15],
                               [300, 750, 200, 100], [300, 750, 200, 100], [300, 760, 40, 15]],
                },
            }],
        });
        if !menu {
            layout["documents"][0]["layout"]["nodeIndex"] = json!([0, 1, 2, 5]);
        }
        let node = |id: i64, role: &str, name: &str| json!({ "backendDOMNodeId": id, "ignored": false, "role": { "value": role }, "name": { "value": name } });
        let tree = json!({ "nodes": [
            node(1, "RootWebArea", "Notes"), node(3, "button", "Options"), node(5, "menu", "Options"),
            node(6, "StaticText", "Options"), node(7, "StaticText", "Copy"),
        ]});
        Snapshot::new(at, &layout, &tree, 1.0, 800, 600)
    }

    #[test]
    fn a_page_is_listed_without_repeating_itself() {
        let page = page(0.0, true).page();
        assert_eq!(
            (page.url.as_str(), page.title.as_str()),
            ("https://example.com/", "Notes")
        );
        let lines: Vec<_> = page.elements.iter().map(Element::to_string).collect();
        assert_eq!(
            lines,
            [
                "button \"Options\" (button#go)",
                "menu \"Options\" (div.menu.card)",
                "\"Copy\""
            ]
        );
        let menu = page.elements[1].area;
        assert_eq!((menu.x, menu.y, menu.w, menu.h), (300, 50, 200, 100));
    }

    #[test]
    fn changes_get_the_name_of_what_fills_them() {
        let pages = [page(0.0, false), page(1.0, true), page(3.0, false)];
        let area = |x, y, w, h| Rect { x, y, w, h };
        let menu = "menu \"Options\" (div.menu.card)";
        // Opened, flashed while open, and closed.
        for (start, end) in [(0.9, 1.0), (1.4, 1.43), (2.9, 3.0)] {
            assert_eq!(
                place(&pages, area(288, 48, 224, 112), start, end).as_deref(),
                Some(menu)
            );
        }
        // A part of it, and something that is on neither page.
        assert_eq!(
            place(&pages, area(304, 64, 32, 16), 1.4, 1.43).unwrap(),
            format!("inside {menu}")
        );
        assert_eq!(place(&pages, area(0, 400, 160, 160), 3.5, 3.6), None);
    }

    #[test]
    fn clicks_name_the_control() {
        let pages = [page(0.0, false), page(1.0, true)];
        assert_eq!(
            clicked(&pages, 0.5, 150.0, 215.0).unwrap(),
            "button \"Options\" (button#go)"
        );
        assert_eq!(clicked(&pages, 1.5, 310.0, 62.0).unwrap(), "\"Copy\"");
        assert_eq!(clicked(&pages, 1.5, 700.0, 500.0).unwrap(), "body");
    }

    #[test]
    fn selectors_are_short() {
        assert_eq!(
            selector("div", "", "", "flex md:p-4 px-2 rounded"),
            "div.flex.px-2"
        );
        assert_eq!(selector("div", "save", "x", "a"), "div[data-testid=save]");
        assert_eq!(selector("div", "", "a:b", ""), "div");
    }
}
