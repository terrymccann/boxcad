// Asking the user where a project file is, and whether unsaved changes may be
// thrown away. In the app these are the system's own dialogs.

import { ask, open, save } from "@tauri-apps/plugin-dialog";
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

/** Ask before throwing away changes that were never saved. True means go ahead. */
export async function mayDiscard(name: string): Promise<boolean> {
  const message = `"${name}" has changes that are not saved. They will be lost.`;
  if (!inApp) return window.confirm(message);
  return ask(message, {
    title: "Unsaved changes",
    kind: "warning",
    okLabel: "Discard changes",
    cancelLabel: "Cancel",
  });
}
