// A small menu that drops from a button: press the button to open it, press an
// item to choose, press anywhere else or Escape to put it away.

export interface MenuItem {
  label: string;
  /** Shown dimmed at the right, such as a keyboard shortcut. */
  detail?: string;
  run(): void;
}

/**
 * Attach a menu to `button`, placed in `host` by the CSS class `placement`.
 * The button's aria-expanded says whether the menu is open.
 */
export function attachMenu(host: HTMLElement, button: HTMLButtonElement, placement: string, items: MenuItem[]) {
  const menu = document.createElement("div");
  menu.className = `menu surface ${placement}`;
  menu.setAttribute("role", "menu");
  menu.hidden = true;
  button.setAttribute("aria-haspopup", "menu");
  button.setAttribute("aria-expanded", "false");

  const setOpen = (open: boolean) => {
    menu.hidden = !open;
    button.setAttribute("aria-expanded", String(open));
    if (open) (menu.firstElementChild as HTMLElement).focus();
  };

  for (const entry of items) {
    const item = document.createElement("button");
    item.type = "button";
    item.setAttribute("role", "menuitem");
    const label = document.createElement("span");
    label.textContent = entry.label;
    item.appendChild(label);
    if (entry.detail) {
      const detail = document.createElement("span");
      detail.className = "menu-detail";
      detail.textContent = entry.detail;
      item.appendChild(detail);
    }
    item.addEventListener("click", () => {
      setOpen(false);
      entry.run();
    });
    menu.appendChild(item);
  }

  button.addEventListener("click", () => setOpen(menu.hidden));
  window.addEventListener(
    "pointerdown",
    (e) => {
      const target = e.target as Node;
      if (!menu.hidden && !menu.contains(target) && !button.contains(target)) setOpen(false);
    },
    true,
  );
  window.addEventListener(
    "keydown",
    (e) => {
      if (e.key !== "Escape" || menu.hidden) return;
      setOpen(false);
      button.focus();
      e.stopImmediatePropagation();
    },
    true,
  );
  host.appendChild(menu);
}
