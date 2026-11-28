// Looking for a newer Box CAD and offering to install it. Nothing is ever
// installed without the user pressing a button.

import { getVersion } from "@tauri-apps/api/app";
import { relaunch } from "@tauri-apps/plugin-process";
import { check } from "@tauri-apps/plugin-updater";
import { inApp, type LicenseStanding } from "./api";

/** An update that can be offered: what it is, and how to install it. */
export interface Offer {
  version: string;
  /** The day it was released, as YYYY-MM-DD, when the server says. */
  released: string | null;
  install(): Promise<void>;
}

export interface UpdateHost {
  /** Where the app stands on its license, to warn before an update it does not cover. */
  license(): LicenseStanding | null;
  /** Report something that went well or badly. */
  say(message: string, good: boolean): void;
}

let checking = false;

/** The running app's version, or null in a plain browser. */
export async function appVersion(): Promise<string | null> {
  return inApp ? getVersion().catch(() => null) : null;
}

/**
 * Look for a newer version. A quiet check, made at launch, says nothing unless
 * there is one. A check the user asked for also reports "up to date" and failures.
 */
export async function checkForUpdates(pill: UpdatePill, host: UpdateHost, asked: boolean) {
  if (!inApp) {
    if (asked) host.say("Updates are checked in the Box CAD app, not in a browser", false);
    return;
  }
  if (checking) return;
  checking = true;
  try {
    const update = await check();
    if (!update) {
      if (asked) host.say("Box CAD is up to date", true);
      return;
    }
    pill.offer({
      version: update.version,
      released: update.date ? update.date.slice(0, 10) : null,
      install: async () => {
        await update.downloadAndInstall();
        await relaunch();
      },
    });
  } catch (problem) {
    if (asked) host.say(`Could not check for updates: ${problem}`, false);
  } finally {
    checking = false;
  }
}

/** The pill that offers an update, at the bottom right. */
export class UpdatePill {
  private root = document.createElement("div");
  private text = document.createElement("p");
  private install = document.createElement("button");
  private later = document.createElement("button");

  constructor(host: HTMLElement, private app: UpdateHost) {
    this.root.className = "update-pill surface";
    this.root.setAttribute("role", "status");
    this.root.hidden = true;
    this.install.type = this.later.type = "button";
    this.install.className = "update-install";
    this.later.className = "update-later";
    this.later.textContent = "Not now";
    this.later.addEventListener("click", () => (this.root.hidden = true));
    const buttons = document.createElement("div");
    buttons.className = "update-buttons";
    buttons.append(this.later, this.install);
    this.root.append(this.text, buttons);
    host.appendChild(this.root);
  }

  /** Offer an update, saying so first if the license would not cover it. */
  offer(offer: Offer) {
    const license = this.app.license();
    // A license covers versions released on or before its update date. Dates
    // written as YYYY-MM-DD compare correctly as text.
    const uncovered =
      license?.state === "licensed" && offer.released !== null && offer.released > license.updates_until;
    this.text.textContent = uncovered
      ? `Box CAD ${offer.version} is available, but it is newer than your license covers. Installing it will need a renewal to export.`
      : `Box CAD ${offer.version} is available.`;
    this.install.textContent = uncovered ? "Install anyway" : "Install and restart";
    this.install.disabled = this.later.disabled = false;
    this.install.onclick = () => {
      this.text.textContent = `Downloading Box CAD ${offer.version}…`;
      this.install.disabled = this.later.disabled = true;
      offer.install().catch((problem) => {
        this.root.hidden = true;
        this.app.say(`The update could not be installed: ${problem}`, false);
      });
    };
    this.root.hidden = false;
  }
}
