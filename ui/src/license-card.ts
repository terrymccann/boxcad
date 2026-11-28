// The license card: where the app stands on its trial or license, and the
// place to paste a license key. It opens from the project menu.

import type { LicenseStanding } from "./api";
import { CardFrame } from "./fields";

export interface LicenseActions {
  /** Rejects with the reason if the key is refused. */
  enter(key: string): Promise<void>;
  remove(): Promise<void>;
  closed(): void;
}

/** A few words on where the app stands, for the project menu. */
export function standingInBrief(license: LicenseStanding): string {
  switch (license.state) {
    case "licensed":
      return "Licensed";
    case "trial":
      return `Trial, ${days(license.days_left)} left`;
    case "needs_renewal":
      return "Needs renewal";
    case "trial_ended":
      return "Trial ended";
  }
}

export class LicenseCard {
  private frame: CardFrame;
  private status = document.createElement("p");
  private detail = document.createElement("p");
  private entry = document.createElement("div");
  private key = document.createElement("textarea");
  private remove = document.createElement("button");

  constructor(host: HTMLElement, private actions: LicenseActions) {
    this.frame = new CardFrame(host, "License", actions.closed);
    this.frame.title.textContent = "License";
    this.status.className = "license-status";
    this.detail.className = "license-detail";

    const label = document.createElement("label");
    label.className = "license-label";
    label.textContent = "License key";
    this.key.rows = 4;
    this.key.spellcheck = false;
    this.key.autocapitalize = "off";
    this.key.placeholder = "Paste your license key";
    label.appendChild(this.key);

    const activate = document.createElement("button");
    activate.type = "button";
    activate.className = "card-button primary";
    activate.textContent = "Activate";
    activate.addEventListener("click", () => {
      if (!this.key.value.trim()) {
        this.frame.fail("Paste a license key first");
        return;
      }
      void this.frame.run(() => this.actions.enter(this.key.value));
    });

    const buy = document.createElement("p");
    buy.className = "license-detail";
    buy.textContent = "Licenses are sold at boxcad.app.";
    this.entry.append(label, activate, buy);

    this.remove.type = "button";
    this.remove.className = "card-button";
    this.remove.textContent = "Remove license from this computer";
    this.remove.addEventListener("click", () => void this.frame.run(() => this.actions.remove()));

    this.frame.body.append(this.status, this.detail, this.entry, this.remove);
  }

  get open(): boolean {
    return this.frame.open;
  }

  setOpen(open: boolean) {
    if (this.frame.setOpen(open) && open && !this.entry.hidden) this.key.focus();
  }

  update(license: LicenseStanding) {
    const licensed = license.state === "licensed";
    this.entry.hidden = licensed;
    this.remove.hidden = license.state === "trial" || license.state === "trial_ended";
    if (licensed) this.key.value = "";
    this.frame.fail(null);

    switch (license.state) {
      case "licensed":
        this.status.textContent = `Licensed to ${license.name}.`;
        this.detail.textContent = `Includes every version released through ${longDate(license.updates_until)}. It keeps working after that.`;
        break;
      case "trial":
        this.status.textContent = `Trial: ${days(license.days_left)} left.`;
        this.detail.textContent = "Everything works during the trial. After it, you can still open and save designs, but not export.";
        break;
      case "trial_ended":
        this.status.textContent = "The trial has ended.";
        this.detail.textContent = "You can still open and save designs. Enter a license to export.";
        break;
      case "needs_renewal":
        this.status.textContent = `${license.name}'s license needs renewing for this version.`;
        this.detail.textContent =
          `It covers versions released through ${longDate(license.updates_until)}, and this one is newer. ` +
          (license.days_left > 0
            ? `Export keeps working for ${days(license.days_left)}.`
            : "Renew to export, or keep using an earlier version.");
        break;
    }
  }
}

function days(n: number): string {
  return `${n} day${n === 1 ? "" : "s"}`;
}

/** A date from the core, such as 2027-11-28, written out for reading. */
function longDate(date: string): string {
  const [year, month, day] = date.split("-").map(Number);
  return new Date(year, month - 1, day).toLocaleDateString(undefined, { dateStyle: "long" });
}
