//! Edit state. Source files are never modified; edits are data that is applied when saving.
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet, HashSet};
use std::sync::Arc;

pub type Uid = u32;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PageRef {
    /// stable while the page exists, also across reordering
    pub uid: Uid,
    /// index into the session's source files; None is a blank page
    pub src: Option<u32>,
    pub index: u32,
    /// extra clockwise quarter turns
    pub rot: u8,
    /// left, bottom, right, top in user space
    pub crop: Option<[f32; 4]>,
    /// size of a blank page
    pub blank: Option<[f32; 2]>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum AnnotKind {
    Highlight,
    Underline,
    Strikeout,
    Ink,
    Marker,
    Rect,
    Ellipse,
    Line,
    Arrow,
    Text,
    Note,
    Image,
}

/// Geometry is in the page's user space.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Annot {
    pub id: String,
    pub page: Uid,
    pub kind: AnnotKind,
    /// #rrggbb
    pub color: String,
    #[serde(default)]
    pub fill: Option<String>,
    #[serde(default = "one")]
    pub width: f32,
    #[serde(default = "one")]
    pub opacity: f32,
    /// left, bottom, right, top
    pub rect: [f32; 4],
    /// text markup areas
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub quads: Vec<[f32; 4]>,
    /// strokes as x, y pairs
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub strokes: Vec<Vec<f32>>,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub text: String,
    #[serde(default = "twelve")]
    pub size: f32,
    /// clockwise quarter turns of the page when text or an image was placed
    #[serde(default)]
    pub turn: u8,
    /// key of an image held by the session
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub image: Option<String>,
}
fn one() -> f32 {
    1.0
}
fn twelve() -> f32 {
    12.0
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Band {
    pub left: String,
    pub center: String,
    pub right: String,
}
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Watermark {
    pub text: String,
    pub color: String,
    pub opacity: f32,
    pub size: f32,
    /// degrees counter-clockwise
    pub angle: f32,
}
/// Text may contain {page}, {pages}, {title} and {date}.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Decor {
    pub header: Band,
    pub footer: Band,
    pub size: f32,
    pub color: String,
    pub watermark: Option<Watermark>,
    /// #rrggbb drawn behind the page
    pub background: Option<String>,
    pub skip_first: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct OutlineNode {
    pub title: String,
    pub page: Option<Uid>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub uri: Option<String>,
    #[serde(default)]
    pub children: Vec<OutlineNode>,
}

/// Other words for a piece of text that is already in the page.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct TextEdit {
    pub page: Uid,
    /// number of the piece's first letter in drawing order
    pub block: u32,
    /// what stood there, to notice if it is not the same text any more
    pub was: String,
    pub text: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct EditState {
    pub pages: Vec<PageRef>,
    pub annots: Vec<Annot>,
    /// annotations of the source file to drop: "nm" or "#index"
    pub removed: BTreeSet<(Uid, String)>,
    pub form: BTreeMap<String, String>,
    pub meta: Option<BTreeMap<String, String>>,
    pub outline: Option<Vec<OutlineNode>>,
    pub decor: Option<Decor>,
    #[serde(default)]
    pub texts: Vec<TextEdit>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(tag = "op", rename_all = "camelCase")]
pub enum Op {
    Rotate {
        pages: Vec<Uid>,
        by: i32,
    },
    Delete {
        pages: Vec<Uid>,
    },
    /// Places the pages, in document order, before the page now at `to`.
    Move {
        pages: Vec<Uid>,
        to: usize,
    },
    Duplicate {
        pages: Vec<Uid>,
    },
    InsertBlank {
        at: usize,
        size: [f32; 2],
    },
    InsertFrom {
        at: usize,
        src: u32,
        indices: Vec<u32>,
    },
    Crop {
        pages: Vec<Uid>,
        crops: Vec<Option<[f32; 4]>>,
    },
    PutAnnot {
        annot: Annot,
    },
    PutAnnots {
        annots: Vec<Annot>,
    },
    DeleteAnnots {
        ids: Vec<String>,
    },
    RemoveExisting {
        page: Uid,
        key: String,
    },
    SetForm {
        name: String,
        value: String,
    },
    ClearForm {
        names: Vec<String>,
    },
    SetMeta {
        meta: BTreeMap<String, String>,
    },
    SetOutline {
        outline: Vec<OutlineNode>,
    },
    SetDecor {
        decor: Option<Decor>,
    },
    SetText {
        edit: TextEdit,
    },
}

const MAX_UNDO: usize = 200;

/// Edit history of one open document.
pub struct Session {
    state: Arc<EditState>,
    undo: Vec<Arc<EditState>>,
    redo: Vec<Arc<EditState>>,
    clean: Arc<EditState>,
    next_uid: Uid,
}

impl Session {
    pub fn new(pages: u32) -> Self {
        let state = Arc::new(EditState {
            pages: (0..pages)
                .map(|i| PageRef {
                    uid: i + 1,
                    src: Some(0),
                    index: i,
                    rot: 0,
                    crop: None,
                    blank: None,
                })
                .collect(),
            ..Default::default()
        });
        Session {
            clean: state.clone(),
            state,
            undo: vec![],
            redo: vec![],
            next_uid: pages + 1,
        }
    }
    /// Starts over on a freshly saved file whose pages keep the ids they had.
    pub fn reopened(uids: &[Uid], next_uid: Uid) -> Self {
        let mut s = Self::new(uids.len() as u32);
        let mut st = (*s.state).clone();
        for (p, u) in st.pages.iter_mut().zip(uids) {
            p.uid = *u;
        }
        s.state = Arc::new(st);
        s.clean = s.state.clone();
        s.next_uid = next_uid.max(s.next_uid);
        s
    }
    pub fn next_uid(&self) -> Uid {
        self.next_uid
    }
    /// Continues from a recovered state; it counts as unsaved.
    pub fn restore(pages: u32, state: EditState) -> Self {
        let mut s = Self::new(pages);
        s.next_uid = state
            .pages
            .iter()
            .map(|p| p.uid + 1)
            .max()
            .unwrap_or(1)
            .max(s.next_uid);
        s.undo.push(s.state.clone());
        s.state = Arc::new(state);
        s
    }
    pub fn state(&self) -> &Arc<EditState> {
        &self.state
    }
    pub fn dirty(&self) -> bool {
        !Arc::ptr_eq(&self.state, &self.clean) && *self.state != *self.clean
    }
    pub fn can_undo(&self) -> bool {
        !self.undo.is_empty()
    }
    pub fn can_redo(&self) -> bool {
        !self.redo.is_empty()
    }
    pub fn undo(&mut self) -> bool {
        let Some(s) = self.undo.pop() else {
            return false;
        };
        self.redo.push(std::mem::replace(&mut self.state, s));
        true
    }
    pub fn redo(&mut self) -> bool {
        let Some(s) = self.redo.pop() else {
            return false;
        };
        self.undo.push(std::mem::replace(&mut self.state, s));
        true
    }

    pub fn apply(&mut self, op: Op) -> Result<(), String> {
        let mut s = (*self.state).clone();
        let mut next = self.next_uid;
        let mut fresh = || {
            next += 1;
            next - 1
        };
        match op {
            Op::Rotate { pages, by } => {
                let set = known(&s, &pages)?;
                for p in s.pages.iter_mut().filter(|p| set.contains(&p.uid)) {
                    p.rot = (p.rot as i32 + by).rem_euclid(4) as u8;
                }
            }
            Op::Delete { pages } => {
                let set = known(&s, &pages)?;
                if set.len() >= s.pages.len() {
                    return Err("A document must keep at least one page.".into());
                }
                s.pages.retain(|p| !set.contains(&p.uid));
                s.annots.retain(|a| !set.contains(&a.page));
                s.removed.retain(|r| !set.contains(&r.0));
                s.texts.retain(|t| !set.contains(&t.page));
            }
            Op::Move { pages, to } => {
                let set = known(&s, &pages)?;
                let to = to.min(s.pages.len());
                let before = s.pages[..to]
                    .iter()
                    .filter(|p| !set.contains(&p.uid))
                    .count();
                let (moved, mut rest): (Vec<_>, Vec<_>) =
                    s.pages.into_iter().partition(|p| set.contains(&p.uid));
                rest.splice(before..before, moved);
                s.pages = rest;
            }
            Op::Duplicate { pages } => {
                let set = known(&s, &pages)?;
                let mut out = Vec::with_capacity(s.pages.len() + set.len());
                let mut copies = vec![];
                for p in s.pages {
                    let dup = set.contains(&p.uid).then(|| PageRef {
                        uid: fresh(),
                        ..p.clone()
                    });
                    let from = p.uid;
                    out.push(p);
                    if let Some(d) = dup {
                        copies.push((from, d.uid));
                        out.push(d);
                    }
                }
                s.pages = out;
                for (from, to) in copies {
                    let extra: Vec<_> = s
                        .annots
                        .iter()
                        .filter(|a| a.page == from)
                        .map(|a| Annot {
                            page: to,
                            id: format!("{}-c{to}", a.id),
                            ..a.clone()
                        })
                        .collect();
                    s.annots.extend(extra);
                    let gone: Vec<_> = s
                        .removed
                        .iter()
                        .filter(|r| r.0 == from)
                        .map(|r| (to, r.1.clone()))
                        .collect();
                    s.removed.extend(gone);
                    let texts: Vec<_> = s
                        .texts
                        .iter()
                        .filter(|t| t.page == from)
                        .map(|t| TextEdit {
                            page: to,
                            ..t.clone()
                        })
                        .collect();
                    s.texts.extend(texts);
                }
            }
            Op::InsertBlank { at, size } => {
                if !size.iter().all(|v| (3.0..=14400.0).contains(v)) {
                    return Err("That page size is not valid.".into());
                }
                let at = at.min(s.pages.len());
                s.pages.insert(
                    at,
                    PageRef {
                        uid: fresh(),
                        src: None,
                        index: 0,
                        rot: 0,
                        crop: None,
                        blank: Some(size),
                    },
                );
            }
            Op::InsertFrom { at, src, indices } => {
                let at = at.min(s.pages.len());
                let new: Vec<_> = indices
                    .into_iter()
                    .map(|index| PageRef {
                        uid: fresh(),
                        src: Some(src),
                        index,
                        rot: 0,
                        crop: None,
                        blank: None,
                    })
                    .collect();
                s.pages.splice(at..at, new);
            }
            Op::Crop { pages, crops } => {
                known(&s, &pages)?;
                if pages.len() != crops.len() {
                    return Err("Crop list does not match the pages.".into());
                }
                for (uid, crop) in pages.iter().zip(crops) {
                    if crop.is_some_and(|c| !(c[2] - c[0] >= 5.0 && c[3] - c[1] >= 5.0)) {
                        return Err("The crop area is too small.".into());
                    }
                    s.pages.iter_mut().find(|p| p.uid == *uid).unwrap().crop = crop;
                }
            }
            Op::PutAnnot { annot } => put(&mut s, annot)?,
            Op::PutAnnots { annots } => {
                for a in annots {
                    put(&mut s, a)?;
                }
            }
            Op::DeleteAnnots { ids } => {
                let ids: HashSet<_> = ids.into_iter().collect();
                s.annots.retain(|a| !ids.contains(&a.id));
            }
            Op::RemoveExisting { page, key } => {
                known(&s, &[page])?;
                s.removed.insert((page, key));
            }
            Op::SetForm { name, value } => drop(s.form.insert(name, value)),
            Op::ClearForm { names } => s.form.extend(names.into_iter().map(|n| (n, String::new()))),
            Op::SetMeta { meta } => s.meta = Some(meta),
            Op::SetOutline { outline } => s.outline = Some(outline),
            Op::SetDecor { decor } => s.decor = decor,
            Op::SetText { edit } => {
                known(&s, &[edit.page])?;
                s.texts
                    .retain(|t| (t.page, t.block) != (edit.page, edit.block));
                // Back to the old words is no change at all.
                if edit.text != edit.was {
                    s.texts.push(edit);
                    s.texts.sort_by_key(|t| (t.page, t.block));
                }
            }
        }
        if s == *self.state {
            return Ok(());
        }
        self.next_uid = next;
        self.undo
            .push(std::mem::replace(&mut self.state, Arc::new(s)));
        if self.undo.len() > MAX_UNDO {
            self.undo.remove(0);
        }
        self.redo.clear();
        Ok(())
    }
}

fn known(s: &EditState, pages: &[Uid]) -> Result<HashSet<Uid>, String> {
    let all: HashSet<_> = s.pages.iter().map(|p| p.uid).collect();
    if pages.is_empty() || !pages.iter().all(|p| all.contains(p)) {
        return Err("Those pages are no longer in the document.".into());
    }
    Ok(pages.iter().copied().collect())
}

fn put(s: &mut EditState, a: Annot) -> Result<(), String> {
    known(s, &[a.page])?;
    let finite = a
        .rect
        .iter()
        .chain(a.quads.iter().flatten())
        .chain(a.strokes.iter().flatten())
        .chain([&a.width, &a.opacity, &a.size])
        .all(|v| v.is_finite());
    if !finite || a.id.is_empty() {
        return Err("The annotation is not valid.".into());
    }
    match s.annots.iter_mut().find(|x| x.id == a.id) {
        Some(x) => *x = a,
        None => s.annots.push(a),
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    fn uids(s: &Session) -> Vec<Uid> {
        s.state().pages.iter().map(|p| p.uid).collect()
    }
    fn note(id: &str, page: Uid) -> Annot {
        serde_json::from_value(serde_json::json!({"id": id, "page": page, "kind": "note", "color": "#ffcc00", "rect": [1, 1, 20, 20], "text": "hi"})).unwrap()
    }

    #[test]
    fn move_delete_rotate_and_undo() {
        let mut s = Session::new(5);
        s.apply(Op::Move {
            pages: vec![1, 2],
            to: 4,
        })
        .unwrap();
        assert_eq!(uids(&s), [3, 4, 1, 2, 5]);
        s.apply(Op::Move {
            pages: vec![5],
            to: 0,
        })
        .unwrap();
        assert_eq!(uids(&s), [5, 3, 4, 1, 2]);
        s.apply(Op::Delete { pages: vec![3, 1] }).unwrap();
        s.apply(Op::Rotate {
            pages: vec![5],
            by: -1,
        })
        .unwrap();
        assert_eq!(
            (uids(&s), s.state().pages[0].rot, s.dirty()),
            (vec![5, 4, 2], 3, true)
        );
        while s.undo() {}
        assert_eq!((uids(&s), s.dirty()), (vec![1, 2, 3, 4, 5], false));
        while s.redo() {}
        assert_eq!(uids(&s), [5, 4, 2]);
    }

    #[test]
    fn refuses_to_empty_the_document_or_touch_unknown_pages() {
        let mut s = Session::new(2);
        assert!(s.apply(Op::Delete { pages: vec![1, 2] }).is_err());
        assert!(s
            .apply(Op::Rotate {
                pages: vec![9],
                by: 1
            })
            .is_err());
        assert!(!s.can_undo() && !s.dirty());
    }

    #[test]
    fn duplicates_carry_annotations_and_new_ids() {
        let mut s = Session::new(2);
        s.apply(Op::PutAnnot {
            annot: note("a", 1),
        })
        .unwrap();
        s.apply(Op::Duplicate { pages: vec![1] }).unwrap();
        assert_eq!(uids(&s), [1, 3, 2]);
        assert_eq!(
            s.state().annots.iter().map(|a| a.page).collect::<Vec<_>>(),
            [1, 3]
        );
        s.apply(Op::Delete { pages: vec![1] }).unwrap();
        assert_eq!(s.state().annots.len(), 1);
    }

    #[test]
    fn changed_words_follow_their_page() {
        let mut s = Session::new(2);
        let edit = |page, text: &str| Op::SetText {
            edit: TextEdit {
                page,
                block: 3,
                was: "old".into(),
                text: text.into(),
            },
        };
        s.apply(edit(1, "new")).unwrap();
        s.apply(edit(1, "newer")).unwrap();
        s.apply(Op::Duplicate { pages: vec![1] }).unwrap();
        assert_eq!(
            s.state()
                .texts
                .iter()
                .map(|t| (t.page, &t.text[..]))
                .collect::<Vec<_>>(),
            [(1, "newer"), (3, "newer")]
        );
        s.apply(Op::Delete { pages: vec![1] }).unwrap();
        s.apply(edit(3, "old")).unwrap();
        assert!(s.state().texts.is_empty() && s.apply(edit(9, "x")).is_err());
        s.undo();
        assert_eq!(s.state().texts.len(), 1);
    }

    #[test]
    fn returning_to_the_saved_content_is_not_dirty() {
        let mut s = Session::new(3);
        for _ in 0..4 {
            s.apply(Op::Rotate {
                pages: vec![2],
                by: 1,
            })
            .unwrap();
        }
        assert!(!s.dirty());
        let mut n = note("a", 1);
        n.rect[0] = f32::NAN;
        assert!(s.apply(Op::PutAnnot { annot: n }).is_err());
    }

    #[test]
    fn restore_keeps_edits_and_never_reuses_ids() {
        let mut a = Session::new(3);
        a.apply(Op::InsertBlank {
            at: 1,
            size: [100.0, 100.0],
        })
        .unwrap();
        let json = serde_json::to_string(&**a.state()).unwrap();
        let mut b = Session::restore(3, serde_json::from_str(&json).unwrap());
        assert!(b.dirty());
        b.apply(Op::Duplicate { pages: vec![4] }).unwrap();
        assert_eq!(uids(&b), [1, 4, 5, 2, 3]);
    }
}
