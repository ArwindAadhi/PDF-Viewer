export type Rect = [number, number, number, number]; // left, bottom, right, top in PDF user space
export interface Geom { bbox: Rect; rot: number }
export interface PageView { uid: number; w: number; h: number; key: string; blank: boolean }
export type AnnotKind = "highlight" | "underline" | "strikeout" | "ink" | "marker" | "rect" | "ellipse" | "line" | "arrow" | "text" | "note" | "image";
export interface Annot {
  id: string; page: number; kind: AnnotKind; color: string; fill?: string | null; width: number; opacity: number; rect: Rect;
  quads?: Rect[]; strokes?: number[][]; text?: string; size: number; turn: number; image?: string;
}
export interface OutlineNode { title: string; page: number | null; children: OutlineNode[]; uri?: string | null }
export interface Band { left: string; center: string; right: string }
export interface Watermark { text: string; color: string; opacity: number; size: number; angle: number }
export interface Decor { header: Band; footer: Band; size: number; color: string; watermark: Watermark | null; background: string | null; skip_first: boolean }
export interface DocState {
  id: number; rev: number; dirty: boolean; canUndo: boolean; canRedo: boolean; pages: PageView[]; annots: Annot[];
  removed: [number, string][]; form: Record<string, string>; decor: Decor | null; meta: Record<string, string> | null; outline: OutlineNode[] | null;
}
export interface DocRow {
  id: number; path: string; name: string; kind: string; size: number; mtime: number; created: number; pages: number | null; title: string | null;
  added: number; opened: number | null; inLibrary: boolean; favorite: boolean; pinned: boolean; page: number; view: Partial<View> | null;
  indexed: boolean; tags: string[]; collections: number[]; category?: string; missing?: boolean;
}
export interface Opened { row: DocRow; encrypted: boolean; state: DocState; sizesExact: boolean; recovery: boolean }
export interface Saved { row: DocRow; encrypted: boolean; state: DocState }
export interface Link { rect: Rect; page: number | null; uri: string | null }
export interface FileAnnot { index: number; name: string; subtype: number; contents: string; author: string; data: string; rect: Rect; flags: number; field: Field | null }
export interface Field { name: string; kind: number; value: string; flags: number; options: string[]; checked: boolean; export: string }
export interface PageMeta { geom: Geom; links: Link[]; annots: FileAnnot[] }
export interface PageText { text: string; boxes: number[] }
export interface Hit { uid: number; page: number; start: number; end: number; snippet: string; a: number; b: number }
export interface SearchBatch { hits: Hit[]; searched: number; total: number; done: boolean; capped: boolean }
export interface Bookmark { id: number; page: number; title: string }
export interface AppError { code: string; message: string }

export type Fit = "width" | "page" | "none";
export interface View { page: number; fy: number; zoom: number; fit: Fit; spread: boolean; cover: boolean; continuous: boolean }
export interface UiSettings {
  theme: "system" | "light" | "dark" | "contrast"; paper: "normal" | "dark" | "sepia"; background: string | null;
  panel: boolean; panelTab: string; panelWidth: number; memoryMb: number; diskMb: number; restoreTabs: boolean; defaultFit: Fit; officeFolder: string; tesseractFolder: string; ocrLanguage: string;
}
export interface SearchState { query: string; matchCase: boolean; wholeWord: boolean; hits: Hit[]; at: number; searched: number; total: number; done: boolean; capped: boolean }
export interface Sel { a: [page: number, char: number]; b: [page: number, char: number] }
export interface Tab {
  id: number; db: number; path: string; name: string; encrypted: boolean; state: DocState; view: View;
  jump: { page: number; y?: number; n: number } | null; search: SearchState | null; sel: Sel | null; disk: "ok" | "changed" | "missing";
  picked: number[]; marks: Bookmark[]; recovery: boolean; form: number;
}
