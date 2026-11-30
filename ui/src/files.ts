// Asking the user where a project file is, and whether unsaved changes may be
// thrown away. In the app these are the system's own dialogs.

import { message, open, save } from "@tauri-apps/plugin-dialog";
import { inApp } from "./api";

const PROJECT_FILES = [{ name: "Box CAD project", extensions: ["boxcad"] }];

/** Ask which project to open. Null if the user backs out. */
export async function chooseFileToOpen(): Promise<string | null> {
  // In a plain browser there are no system dialogs, so a typed path stands in.
  if (!inApp) return window.prompt("Path of the project to open");
  const path = await open({ title: "Open a project", filters: PROJECT_FILES, multiple: false, directory: false });
  return typeof path === "string" ? path : null;
}

/** Ask where to save a project. Null if the user backs out. */
export async function chooseFileToSave(name: string): Promise<string | null> {
  if (!inApp) return window.prompt("Path to save the project to", `/tmp/${name}.boxcad`);
  return save({ title: "Save the project", defaultPath: `${name}.boxcad`, filters: PROJECT_FILES });
}

const EXPORT_FILES = {
  svg: { name: "SVG drawing", extensions: ["svg"] },
  lbrn2: { name: "LightBurn project", extensions: ["lbrn2"] },
};

/** Ask where to write an exported file. Null if the user backs out. */
export async function chooseFileToExport(name: string, format: "svg" | "lbrn2"): Promise<string | null> {
  if (!inApp) return window.prompt("Path to export to", `/tmp/${name}.${format}`);
  return save({ title: "Export for cutting", defaultPath: `${name}.${format}`, filters: [EXPORT_FILES[format]] });
}

/**
 * Say why export stopped on a part too big for its sheet, and offer the way
 * to make room for it. True if the user wants the material card.
 */
export async function askToMakeRoom(problem: string): Promise<boolean> {
  const text = `${problem}.\n\nA part is never cut down to fit.`;
  if (!inApp) return window.confirm(`${text} Open the material card?`);
  const buttons = { ok: "Open material card", cancel: "Cancel" };
  const answer = await message(text, { title: "A part is too big to cut", kind: "warning", buttons });
  return answer === buttons.ok;
}

/** Ask where to write a fit test strip. Null if the user backs out. */
export async function chooseFileForFitTest(material: string, format: "svg" | "lbrn2"): Promise<string | null> {
  const name = `${material} fit test`;
  if (!inApp) return window.prompt("Path to write the fit test to", `/tmp/${name}.${format}`);
  return save({ title: "Save the fit test strip", defaultPath: `${name}.${format}`, filters: [EXPORT_FILES[format]] });
}

/**
 * Ask what to do with changes that were never saved, before the design is put
 * away: save them, discard them, or cancel and keep working.
 */
export async function askAboutChanges(name: string): Promise<"save" | "discard" | "cancel"> {
  const text = `"${name}" has changes that are not saved.`;
  if (!inApp) {
    // A browser has only two-button questions, so ask twice.
    if (window.confirm(`${text} Save them?`)) return "save";
    return window.confirm("Discard the changes?") ? "discard" : "cancel";
  }
  const buttons = { yes: "Save", no: "Discard changes", cancel: "Cancel" };
  const answer = await message(text, { title: "Unsaved changes", kind: "warning", buttons });
  return answer === buttons.yes ? "save" : answer === buttons.no ? "discard" : "cancel";
}
