# Commands between interface and Rust

Called with `invoke(name, arguments)`; arguments in camelCase. Errors are `{ code, message }`; codes used by the interface:
`password`, `already-open`, `cancelled`, `closed`, `exists`, `signed`, `newer`, `changed`, `error`. Long work takes an `id` for
`cancel` and a channel `on` for progress. Generated from the source.


## commands.rs
| Command | Arguments | Returns | Notes |
|---|---|---|---|
| `startup` | none | `Startup` |  |
| `get_setting` | `key: String` | `Option<Value>` |  |
| `set_setting` | `key: String`, `value: Value` | nothing |  |
| `open_document` | `path: String`, `password: Option<String>` | `Opened` |  |
| `load_sizes` | `doc: u32` | `DocState` | Reads the real size of every page, then returns the document state again. |
| `close_document` | `doc: u32`, `discard: bool` | nothing |  |
| `cancel` | `ids: Vec<String>` | nothing |  |
| `page_meta` | `doc: u32`, `uid: u32` | `PageMeta` |  |
| `page_text` | `doc: u32`, `uid: u32` | `TextView` |  |
| `outline` | `doc: u32` | `Vec<OutlineView>` |  |
| `form_type` | `doc: u32` | `i32` |  |
| `form_names` | `doc: u32` | `Vec<String>` | Names of every field that can be filled in, for clearing a form. |
| `document_info` | `doc: u32` | `Info` |  |
| `search_document` | `doc: u32`, `query: String`, `options: search::Options`, `id: String`, `on: Channel<SearchBatch>` | nothing | Streams matches page by page. `id` can be passed to `cancel`. |
| `save_reading` | `doc: u32`, `page: u32`, `view: Value` | nothing |  |
| `bookmarks` | `doc: u32` | `Vec<document_storage::Bookmark>` |  |
| `add_bookmark` | `doc: u32`, `page: u32`, `title: String` | `Vec<document_storage::Bookmark>` |  |
| `edit_bookmark` | `doc: u32`, `id: i64`, `title: Option<String>` | `Vec<document_storage::Bookmark>` |  |
| `open_link` | `url: String` | nothing | Opens a web or mail link in the default program. The interface asks the reader first. |
| `reveal` | `path: String` | nothing | Shows a file in Explorer. |
| `check_files` | none | `Vec<(u32, &'static str)>` | Open documents whose file changed or vanished on disk. |
| `stats` | none | `Stats` |  |
| `clear_cache` | none | nothing |  |
| `backup_library` | `to: String` | nothing |  |
| `restore_library` | `from: std::path::PathBuf` | `String` | Replaces the library with a backup and returns where the replaced one was kept. |

## convert.rs
| Command | Arguments | Returns | Notes |
|---|---|---|---|
| `convert_info` | none | `Info` |  |
| `convert_probe` | `paths: Vec<String>` | `Vec<Probed>` | Looks at the content of chosen files; the name alone is not trusted. |
| `convert_start` | `items: Vec<Wish>`, `settings: Settings`, `folder: Option<String>`, `combine: bool` | `Vec<Row>` | Queues one job per file, or a single one when pictures are joined into a PDF. |
| `convert_jobs` | none | `Vec<Row>` |  |
| `convert_cancel` | `ids: Vec<u32>` | nothing |  |
| `convert_retry` | `id: u32`, `password: Option<String>` | `Vec<Row>` | Runs a failed or stopped job again as a new one. |
| `convert_clear` | none | nothing | Takes finished jobs off the list. The files stay. |
| `conversion_history` | `limit: u32` | `Vec<Conversion>` |  |
| `clear_conversion_history` | none | nothing |  |
| `check_office` | `folder: String` | `String` | Checks a folder that the user chose for LibreOffice. |
| `check_tesseract` | `folder: String` | `String` | The same for Tesseract. |

## edit.rs
| Command | Arguments | Returns | Notes |
|---|---|---|---|
| `edit` | `doc: u32`, `op: Op` | `DocState` |  |
| `crop_margins` | `doc: u32`, `pages: Vec<u32>`, `margins: Option<[f32; 4]>` | `DocState` | Crops by margins as seen on screen: left, top, right, bottom in points. None removes the crop. |
| `undo` | `doc: u32`, `redo: bool` | `DocState` |  |
| `insert_pdf` | `doc: u32`, `at: usize`, `path: String`, `password: Option<String>`, `range: String` | `DocState` | Inserts pages of another PDF. `range` is text such as "1-3, 7"; empty means all pages. |
| `recover` | `doc: u32`, `accept: bool` | `DocState` | Brings back edits that were not saved before the app closed. |
| `import_image` | `path: String` | `StoredImage` |  |
| `store_drawing` | `png: Vec<u8>` | `StoredImage` | Stores a drawn signature, sent as PNG bytes. |

## inspect.rs
| Command | Arguments | Returns | Notes |
|---|---|---|---|
| `inspect_document` | `doc: u32` | `Inspection` | Describes the file as it was opened, without unsaved edits. |
| `save_attachment` | `doc: u32`, `index: usize`, `path: PathBuf` | nothing | The Windows dialog has asked before an existing file is chosen. |
| `repeated_pages` | `doc: u32`, `id: String`, `on: Channel<Progress>` | `Vec<Vec<Uid>>` | Pages that look exactly the same and contain the same text and edits, first one first. |
| `check_pages` | `doc: u32`, `id: String`, `on: Channel<Progress>` | `Vec<(u32, String)>` | Draws every page once and returns those that fail, with the reason. |
| `compare_documents` | `a: u32`, `b: u32`, `id: String`, `on: Channel<Progress>` | `Vec<Difference>` |  |
| `smaller_copy` | `doc: u32`, `path: PathBuf`, `dpi: Option<f32>`, `quality: u8`, `date: String` | `Smaller` | Writes a smaller copy with the unsaved edits. The open document stays as it is. |

## library.rs
| Command | Arguments | Returns | Notes |
|---|---|---|---|
| `library` | none | `Vec<LibRow>` |  |
| `import` | `paths: Vec<String>` | `Imported` | Adds files, or every supported file below a folder. Files stay where they are. |
| `flag` | `ids: Vec<i64>`, `flag: String`, `on: bool` | nothing |  |
| `tag` | `ids: Vec<i64>`, `add: Vec<String>`, `remove: Vec<String>` | nothing |  |
| `forget_recent` | `ids: Option<Vec<i64>>` | nothing |  |
| `remove_entries` | `ids: Vec<i64>` | nothing |  |
| `collections` | none | `Vec<Collection>` |  |
| `collection_edit` | `id: Option<i64>`, `name: Option<String>` | `Vec<Collection>` |  |
| `collection_file` | `collection: i64`, `ids: Vec<i64>`, `on: bool` | nothing |  |
| `locate_file` | `id: i64`, `path: String` | `DocRow` | Renames without ever replacing an existing file. Connects an entry with the place where the user found its file. |
| `rename_file` | `id: i64`, `name: String` | `DocRow` |  |
| `transfer` | `ids: Vec<i64>`, `folder: String`, `copy: bool` | `Vec<String>` | Moves or copies into a folder. A taken name gets a number; nothing is replaced. |
| `recycle` | `ids: Vec<i64>` | `Vec<String>` | Sends files to the Recycle Bin. |
| `duplicates` | none | `Vec<Vec<i64>>` | Groups of files with identical content. Only files of equal size are read. |
| `build_index` | `id: String`, `on: Channel<IndexProgress>` | `u32` | Reads the text of library PDFs that changed since they were last indexed. |
| `search_library` | `query: String` | `Vec<TextHit>` |  |

## print.rs
| Command | Arguments | Returns | Notes |
|---|---|---|---|
| `printers` | none | `Vec<Printer>` |  |
| `print_document` | `doc: u32`, `job: Job`, `id: String`, `on: Channel<save::Progress>` | `usize` |  |

## save.rs
| Command | Arguments | Returns | Notes |
|---|---|---|---|
| `save_document` | `doc: u32`, `options: SaveOptions` | `Saved` |  |
| `export_pages` | `doc: u32`, `pages: Vec<Uid>`, `path: String`, `replace: bool`, `date: String` | `String` |  |
| `split_document` | `doc: u32`, `parts: Vec<Part>`, `folder: String`, `date: String`, `id: String`, `on: Channel<Progress>` | `Vec<String>` | One file per part, never replacing anything. Returns the files written, also after a stop. |
| `probe_pdf` | `path: String`, `password: Option<String>` | `Probe` | Page count of a file that is about to be merged; asks for a password through the error code. |
| `merge_files` | `items: Vec<MergeItem>`, `path: String`, `replace: bool`, `contents: bool` | `String` |  |

## Page pictures
`http://doc.localhost/page/{document}/{page id}?w=&h=&p=priority&id=request[&b=preview budget in ms][&c=left,bottom,right,top]`
returns BMP or JPEG; header `x-complete` is 1 for a finished page, `x-source` names memory, disk, early or render.
`/thumb/{library id}` and `/image/{key}` return small previews and placed pictures.
