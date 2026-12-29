import { createRoot } from "react-dom/client";
import { App } from "./App";
import "./styles.css";
import "./reader/print";
import "./reader/save";
import "./reader/inspect";
import "./reader/sign";
import "./convert/Convert";
import "./phone";
import { start } from "./start";
import { get, openFile, timings } from "./store";

createRoot(document.getElementById("root")!).render(<App />);
void start();
// Read-only hooks for the benchmark and the UI tests.
Object.assign(window, { offlinepdf: { timings, state: get, open: openFile } });
