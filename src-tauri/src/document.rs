//! Opening PDFs (with or without a password) and rebuilding them from a list of pages.

use crate::pdf_operations::{pdf_path_error, PdfError};
use lopdf::encryption::crypt_filters::{Aes256CryptFilter, CryptFilter};
use lopdf::xref::XrefEntry;
use lopdf::{
    Dictionary, Document, EncryptionState, EncryptionVersion, LoadOptions, Object, ObjectId,
    Permissions, StringFormat,
};
use serde::Serialize;
use std::collections::{BTreeMap, HashSet};
use std::path::Path;
use std::sync::Arc;
use unicode_normalization::UnicodeNormalization;

/// Page attributes that a page may take from its ancestors in the page tree.
const INHERITED_KEYS: [&[u8]; 4] = [b"Resources", b"MediaBox", b"CropBox", b"Rotate"];
/// AES-256 passwords are cut off after this many UTF-8 bytes.
const MAX_PASSWORD_BYTES: usize = 127;

/// Why a PDF cannot be used yet.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Lock {
    /// It does not open without a password.
    Open,
    /// It opens, but its author restricted what may be done with it. Editing needs the
    /// permissions (owner) password.
    Permissions,
}

pub struct OpenedPdf {
    pub doc: Document,
    /// The pages in order. Every page is a separate object directly below the page tree root.
    pub pages: Vec<ObjectId>,
    /// For each page, the object it has in the file. `None` if it is not an object of its own.
    pub source_pages: Vec<Option<ObjectId>>,
    pub is_encrypted: bool,
    pub restricted: bool,
    /// How many pages the file lists that are too damaged to read. They are not in `pages`.
    pub unreadable_pages: usize,
    /// Why a new PDF made from this one would lose content, although it can be shown.
    pub not_editable: Option<&'static str>,
}

pub enum Opening {
    Ready(Box<OpenedPdf>),
    NeedsPassword,
}

/// Open a PDF for reading. The result is always decrypted.
pub fn open(path: &Path, password: Option<&str>) -> Result<Opening, PdfError> {
    let read_error = |error: lopdf::Error| pdf_path_error("读取 PDF", path, error);
    let password = password.unwrap_or("");
    let options = if password.is_empty() {
        LoadOptions::default()
    } else {
        LoadOptions::with_password(password)
    };

    let rebuild = LoadOptions {
        force_reconstruct: true,
        ..options.clone()
    };
    let is_locked = |loaded: &lopdf::Result<Document>| match loaded {
        Ok(doc) => doc.trailer.has(b"Encrypt"),
        Err(error) => matches!(error, lopdf::Error::InvalidPassword),
    };

    let mut loaded = Document::load_with_options(path, options);
    if is_locked(&loaded) && !password.is_empty() {
        // A damaged table of contents can also hide the encryption settings.
        let rebuilt = Document::load_with_options(path, rebuild.clone());
        if !is_locked(&rebuilt) {
            loaded = rebuilt;
        }
    }
    let doc = match loaded {
        Ok(doc) => doc,
        Err(lopdf::Error::InvalidPassword) => return Ok(Opening::NeedsPassword),
        Err(error) => return Err(read_error(error)),
    };

    if doc.trailer.has(b"Encrypt") {
        let is_standard = doc
            .get_encrypted()
            .and_then(|dict| dict.get(b"Filter"))
            .and_then(Object::as_name)
            .is_ok_and(|filter| filter == b"Standard");
        return if !is_standard || !password.is_empty() {
            Err(PdfError::InvalidOperation(
                "不支持这个 PDF 的加密方式".to_string(),
            ))
        } else {
            Ok(Opening::NeedsPassword)
        };
    }

    let first = OpenedPdf::new(doc, password);
    if first.as_ref().is_ok_and(|opened| opened.damage() == 0) {
        return first.map(|opened| Opening::Ready(Box::new(opened)));
    }

    // The table of contents of the file may be wrong. Look for the objects themselves, and use
    // that if it finds more.
    let rebuilt = Document::load_with_options(path, rebuild)
        .ok()
        .and_then(|doc| OpenedPdf::new(doc, password).ok());
    let quality = |opened: &OpenedPdf| (opened.pages.len(), std::cmp::Reverse(opened.damage()));
    let best = match (first, rebuilt) {
        (Ok(first), Some(rebuilt)) if quality(&rebuilt) <= quality(&first) => first,
        (_, Some(rebuilt)) => rebuilt,
        (first, None) => first?,
    };
    Ok(Opening::Ready(Box::new(best)))
}

/// Open a PDF to make a new PDF from it, which will have no password and no restrictions.
pub fn open_for_editing(path: &Path, password: Option<&str>) -> Result<OpenedPdf, PdfError> {
    let has_password = password.is_some_and(|password| !password.is_empty());

    match open(path, password)? {
        Opening::Ready(opened) if opened.restricted => Err(PdfError::InvalidOperation(
            "这个 PDF 限制了编辑，需要权限密码".to_string(),
        )),
        Opening::Ready(opened) if opened.not_editable.is_some() => Err(PdfError::InvalidOperation(
            opened.not_editable.unwrap_or_default().to_string(),
        )),
        Opening::Ready(opened) => Ok(*opened),
        Opening::NeedsPassword if has_password => {
            Err(PdfError::InvalidOperation("密码不正确".to_string()))
        }
        Opening::NeedsPassword => Err(PdfError::InvalidOperation(
            "这个 PDF 已加密，需要密码才能打开".to_string(),
        )),
    }
}

/// Content that lopdf skips without an error. Writing the document again would lose it.
fn unread_content(doc: &mut Document) -> Option<&'static str> {
    let streams = || {
        doc.objects
            .values()
            .filter_map(|object| object.as_stream().ok())
    };

    if let Some(state) = &doc.encryption_state {
        let is_known = |name: &[u8]| {
            state.version() < 4 || name == b"Identity" || state.crypt_filters().contains_key(name)
        };
        let has_own_filter = |stream: &lopdf::Stream| {
            stream
                .filters()
                .is_ok_and(|filters| filters.contains(&b"Crypt".as_slice()))
        };
        if !is_known(state.default_stream_filter())
            || !is_known(state.default_string_filter())
            || streams().any(has_own_filter)
        {
            return Some("不支持这个 PDF 的加密方式，无法编辑");
        }
    }

    let has_unread_stream = streams().any(|stream| {
        stream.content.is_empty()
            && stream.start_position.is_some()
            && !stream
                .dict
                .get(b"Length")
                .is_ok_and(|length| matches!(doc.dereference(length), Ok((_, Object::Integer(0)))))
    });
    let has_unread_object = doc
        .traverse_objects(|_| {})
        .iter()
        .any(|id| !doc.objects.contains_key(id) && is_in_file(doc, *id));
    (has_unread_stream || has_unread_object)
        .then_some("这个 PDF 已损坏，部分内容无法读取。为避免丢失内容，不能编辑")
}

/// Whether the file claims to contain the object.
fn is_in_file(doc: &Document, (number, _): ObjectId) -> bool {
    matches!(
        doc.reference_table.get(number),
        Some(XrefEntry::Normal { .. } | XrefEntry::Compressed { .. })
    )
}

/// Whether the author restricted the document and `password` is not the owner password.
fn is_restricted(doc: &Document, password: &str) -> bool {
    let Some(state) = &doc.encryption_state else {
        return false;
    };

    let mut needed = Permissions::PRINTABLE | Permissions::MODIFIABLE | Permissions::COPYABLE;
    if state.revision() >= 3 {
        needed |= Permissions::ASSEMBLABLE;
    }
    if state.permissions().contains(needed) {
        return false;
    }

    // Loading removed the encryption dictionary, so check the password against a copy of it.
    let Ok(encrypt) = state.encode() else {
        return true;
    };
    let mut probe = Document::with_version("1.7");
    let encrypt_id = probe.add_object(encrypt);
    probe.trailer.set("Encrypt", encrypt_id);
    if let Ok(id) = doc.trailer.get(b"ID") {
        probe.trailer.set("ID", id.clone());
    }
    probe.authenticate_owner_password(password).is_err()
}

struct FlatPages {
    pages: Vec<ObjectId>,
    source_pages: Vec<Option<ObjectId>>,
    unreadable: usize,
}

/// Put every page directly below the page tree root, with the attributes it inherited.
///
/// All tools number pages by this list, so a page picture and a page number always mean the same
/// page.
fn flatten_page_tree(doc: &mut Document) -> Result<FlatPages, PdfError> {
    let no_pages = || PdfError::InvalidOperation("这个 PDF 没有可读取的页面".to_string());
    let root_id = doc
        .catalog()
        .and_then(|catalog| catalog.get(b"Pages"))
        .and_then(Object::as_reference)
        .map_err(|_| no_pages())?;

    let mut pages = Vec::new();
    let mut source_pages = Vec::new();
    let mut unreadable = 0;
    let mut nodes = HashSet::from([root_id]);
    let mut used_pages = HashSet::new();
    let mut stack = vec![(Object::Reference(root_id), Dictionary::new())];

    while let Some((kid, inherited)) = stack.pop() {
        let source_id = kid.as_reference().ok();
        let Ok((resolved_id, Object::Dictionary(dict))) = doc.dereference(&kid) else {
            unreadable += 1;
            continue;
        };
        let source_id = resolved_id.or(source_id);
        let mut dict = dict.clone();

        let is_node = Some(root_id) == source_id
            || dict.has_type(b"Pages")
            || (dict.has(b"Kids") && !dict.has_type(b"Page"));

        if is_node {
            if let Some(id) = source_id {
                if id != root_id && !nodes.insert(id) {
                    continue;
                }
            }
            let mut inherited = inherited;
            for key in INHERITED_KEYS {
                if let Ok(value) = dict.get(key) {
                    let mut value = value.clone();
                    // Share one object instead of copying the resources into every page.
                    if matches!(value, Object::Dictionary(_)) {
                        value = Object::Reference(doc.add_object(value));
                    }
                    inherited.set(key, value);
                }
            }
            let is_empty = dict.get(b"Count").and_then(Object::as_i64).ok() == Some(0);
            let kids = match dict.get_deref(b"Kids", doc).and_then(Object::as_array) {
                Ok(kids) => kids.clone(),
                Err(_) => {
                    // Only the node itself is known to be missing, not how many pages it had.
                    unreadable += usize::from(!is_empty);
                    Vec::new()
                }
            };
            stack.extend(kids.into_iter().rev().map(|kid| (kid, inherited.clone())));
            continue;
        }

        for (key, value) in inherited.iter() {
            if !dict.has(key) {
                dict.set(key.clone(), value.clone());
            }
        }
        dict.set("Type", "Page");
        dict.set("Parent", root_id);

        // A page that is listed twice becomes two pages, so that each can be edited on its own.
        let page_id = match source_id {
            Some(id) if used_pages.insert(id) => {
                doc.objects.insert(id, Object::Dictionary(dict));
                id
            }
            _ => doc.add_object(dict),
        };
        pages.push(page_id);
        source_pages.push(source_id);
    }

    if pages.is_empty() {
        return Err(no_pages());
    }

    for node in nodes {
        if node != root_id {
            doc.objects.remove(&node);
        }
    }
    let root = doc.get_dictionary_mut(root_id).map_err(|_| no_pages())?;
    for key in INHERITED_KEYS {
        root.remove(key);
    }
    root.remove(b"Parent");
    set_kids(root, &pages);

    Ok(FlatPages {
        pages,
        source_pages,
        unreadable,
    })
}

fn set_kids(root: &mut Dictionary, pages: &[ObjectId]) {
    root.set("Type", "Pages");
    root.set("Count", pages.len() as i64);
    root.set(
        "Kids",
        pages
            .iter()
            .copied()
            .map(Object::Reference)
            .collect::<Vec<_>>(),
    );
}

fn page_root(doc: &Document) -> Result<ObjectId, PdfError> {
    Ok(doc.catalog()?.get(b"Pages")?.as_reference()?)
}

/// Call `keep` for every reference in `object`. It may change the reference, or return false to
/// replace it with null.
fn map_references(object: &mut Object, keep: &mut impl FnMut(&mut ObjectId) -> bool) {
    match object {
        Object::Reference(id) => {
            if !keep(id) {
                *object = Object::Null;
            }
        }
        Object::Array(items) => {
            for item in items {
                map_references(item, keep);
            }
        }
        Object::Dictionary(dict) => {
            for (_, value) in dict.iter_mut() {
                map_references(value, keep);
            }
        }
        Object::Stream(stream) => {
            for (_, value) in stream.dict.iter_mut() {
                map_references(value, keep);
            }
        }
        _ => {}
    }
}

impl OpenedPdf {
    fn new(mut doc: Document, password: &str) -> Result<Self, PdfError> {
        let is_encrypted = doc.was_encrypted();
        let restricted = is_encrypted && is_restricted(&doc, password);
        let not_editable = unread_content(&mut doc);
        let flat = flatten_page_tree(&mut doc)?;
        Ok(Self {
            doc,
            pages: flat.pages,
            source_pages: flat.source_pages,
            is_encrypted,
            restricted,
            unreadable_pages: flat.unreadable,
            not_editable,
        })
    }

    fn damage(&self) -> usize {
        self.unreadable_pages + usize::from(self.not_editable.is_some())
    }

    /// A new document with exactly `selection`, in that order, and only the objects those pages
    /// need. References to pages that are left out, or to missing objects, become null.
    pub fn with_pages(&mut self, selection: &[ObjectId]) -> Result<Document, PdfError> {
        self.build(selection, false)
    }

    /// Like [`Self::with_pages`], without copying the objects.
    pub fn into_pages(mut self, selection: &[ObjectId]) -> Result<Document, PdfError> {
        self.build(selection, true)
    }

    fn build(&mut self, selection: &[ObjectId], take: bool) -> Result<Document, PdfError> {
        let root_id = page_root(&self.doc)?;
        let selected: HashSet<ObjectId> = selection.iter().copied().collect();
        let mut available: HashSet<ObjectId> = self.doc.objects.keys().copied().collect();
        for page_id in &self.pages {
            if !selected.contains(page_id) {
                available.remove(page_id);
            }
        }

        let mut new_doc = Document::with_version(self.doc.version.clone());
        for key in [b"Root".as_slice(), b"Info", b"ID"] {
            if let Ok(value) = self.doc.trailer.get(key) {
                new_doc.trailer.set(key, value.clone());
            }
        }

        let mut seen = HashSet::new();
        let mut pending = Vec::new();
        let mut keep = |id: &mut ObjectId, pending: &mut Vec<ObjectId>| {
            if !available.contains(id) {
                return false;
            }
            if seen.insert(*id) {
                pending.push(*id);
            }
            true
        };

        for (_, value) in new_doc.trailer.iter_mut() {
            map_references(value, &mut |id| keep(id, &mut pending));
        }
        while let Some(id) = pending.pop() {
            let object = if take {
                self.doc.objects.remove(&id)
            } else {
                self.doc.objects.get(&id).cloned()
            };
            let Some(mut object) = object else {
                continue;
            };
            if id == root_id {
                set_kids(object.as_dict_mut()?, selection);
            }
            map_references(&mut object, &mut |id| keep(id, &mut pending));
            new_doc.objects.insert(id, object);
        }

        new_doc.max_id = self.doc.max_id;
        Ok(new_doc)
    }
}

/// Put the pages of all documents into one, in order.
pub fn merge(
    documents: impl IntoIterator<Item = Result<OpenedPdf, PdfError>>,
) -> Result<Document, PdfError> {
    let mut merged: Option<(Document, ObjectId)> = None;
    let mut pages = Vec::new();

    for opened in documents {
        let opened = opened?;
        let mut page_ids = opened.pages.clone();
        let mut doc = opened.into_pages(&page_ids)?;
        let source_root = page_root(&doc)?;

        let Some((target, root_id)) = &mut merged else {
            // The title and the bookmarks would only fit the first document.
            doc.trailer.remove(b"Info");
            doc.catalog_mut()?.remove(b"Outlines");
            pages.append(&mut page_ids);
            merged = Some((doc, source_root));
            continue;
        };

        let source_catalog = doc.trailer.get(b"Root")?.as_reference()?;
        doc.objects.remove(&source_root);
        doc.objects.remove(&source_catalog);

        let offset = target.max_id;
        target.max_id = offset.checked_add(doc.max_id).ok_or_else(|| {
            PdfError::InvalidOperation("这些 PDF 的对象太多，无法合并".to_string())
        })?;
        for ((number, generation), mut object) in doc.objects {
            map_references(&mut object, &mut |id| {
                if *id == source_root {
                    *id = *root_id;
                } else {
                    id.0 += offset;
                }
                true
            });
            target.objects.insert((number + offset, generation), object);
        }
        if target.version < doc.version {
            target.version = doc.version;
        }
        pages.extend(
            page_ids
                .into_iter()
                .map(|(number, generation)| (number + offset, generation)),
        );
    }

    let (mut document, root_id) =
        merged.ok_or_else(|| PdfError::InvalidOperation("请至少选择一个 PDF 文件".to_string()))?;
    set_kids(document.get_dictionary_mut(root_id)?, &pages);
    document.prune_objects();
    Ok(document)
}

/// The first character that would keep Apple's PDFKit (macOS Preview, iOS) from accepting the
/// password: it decomposes letters such as `é`, `が` or `한`, although the standard asks for the
/// composed form, and it fails on characters outside the Basic Multilingual Plane.
fn unportable_character(password: &str) -> Option<char> {
    password
        .nfkc()
        .find(|&c| c.len_utf8() == 4 || !std::iter::once(c).nfd().eq([c]))
}

/// Encrypt with AES-256 (PDF 2.0, revision 6). The password opens the document without
/// restrictions.
pub fn encrypt(doc: &mut Document, password: &str) -> Result<(), PdfError> {
    if password.is_empty() {
        return Err(PdfError::InvalidOperation("请输入密码".to_string()));
    }
    if password.len() > MAX_PASSWORD_BYTES {
        return Err(PdfError::InvalidOperation(
            "密码太长：最多 127 个英文字符，或约 40 个汉字".to_string(),
        ));
    }
    if let Some(character) = unportable_character(password) {
        return Err(PdfError::InvalidOperation(format!(
            "密码中不能使用“{character}”：macOS 预览等阅读器会打不开这个文件"
        )));
    }

    let mut key = [0u8; 32];
    let mut file_id = [0u8; 16];
    for buffer in [&mut key[..], &mut file_id[..]] {
        getrandom::fill(buffer)
            .map_err(|error| PdfError::InvalidOperation(format!("无法生成密钥：{error}")))?;
    }

    let filter: Arc<dyn CryptFilter> = Arc::new(Aes256CryptFilter);
    let state = EncryptionState::try_from(EncryptionVersion::V5 {
        encrypt_metadata: true,
        crypt_filters: BTreeMap::from([(b"StdCF".to_vec(), filter)]),
        file_encryption_key: &key,
        stream_filter: b"StdCF".to_vec(),
        string_filter: b"StdCF".to_vec(),
        owner_password: password,
        user_password: password,
        permissions: Permissions::all(),
    })
    .map_err(|error| PdfError::InvalidOperation(format!("不能使用这个密码：{error}")))?;

    // Encrypted files must have an ID.
    if !doc.trailer.has(b"ID") {
        let id = Object::String(file_id.to_vec(), StringFormat::Hexadecimal);
        doc.trailer.set("ID", vec![id.clone(), id]);
    }
    if doc.version.as_str() < "1.7" {
        doc.version = "1.7".to_string();
    }
    doc.encrypt(&state)?;
    Ok(())
}
