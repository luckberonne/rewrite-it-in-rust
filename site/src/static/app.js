/* rewrite-it-in-rust — copy buttons, tabs, mobile nav, scrollspy. No dependencies. */
(() => {
  const qsa = (sel, root = document) => Array.from(root.querySelectorAll(sel));

  /* ---- copy buttons ---- */
  const fallbackCopy = (text) => {
    const area = document.createElement("textarea");
    area.value = text;
    area.setAttribute("readonly", "");
    area.style.position = "fixed";
    area.style.top = "-1000px";
    document.body.appendChild(area);
    area.select();
    document.execCommand("copy");
    area.remove();
  };

  const flash = (btn, label) => {
    if (!btn.dataset.label) btn.dataset.label = btn.textContent;
    btn.textContent = label;
    btn.classList.add("done");
    clearTimeout(btn._timer);
    btn._timer = setTimeout(() => {
      btn.textContent = btn.dataset.label;
      btn.classList.remove("done");
    }, 1500);
  };

  for (const btn of qsa(".copy")) {
    btn.addEventListener("click", async () => {
      const text = btn.dataset.copy || "";
      try {
        if (navigator.clipboard && window.isSecureContext) {
          await navigator.clipboard.writeText(text);
        } else {
          fallbackCopy(text);
        }
        flash(btn, btn.dataset.copied || "Copied");
      } catch {
        fallbackCopy(text);
        flash(btn, btn.dataset.copied || "Copied");
      }
    });
  }

  /* ---- tabs (roving tabindex, arrow keys) ---- */
  for (const list of qsa('[role="tablist"]')) {
    const tabs = qsa('[role="tab"]', list);
    if (!tabs.length) continue;

    const select = (tab) => {
      for (const t of tabs) {
        const on = t === tab;
        t.setAttribute("aria-selected", String(on));
        t.tabIndex = on ? 0 : -1;
        t.classList.toggle("on", on);
        const panel = document.getElementById(t.getAttribute("aria-controls"));
        if (panel) {
          panel.hidden = !on;
          panel.classList.toggle("on", on);
        }
      }
    };

    tabs.forEach((tab, i) => {
      tab.addEventListener("click", () => select(tab));
      tab.addEventListener("keydown", (event) => {
        let next = null;
        if (event.key === "ArrowRight") next = tabs[(i + 1) % tabs.length];
        else if (event.key === "ArrowLeft") next = tabs[(i - 1 + tabs.length) % tabs.length];
        else if (event.key === "Home") next = tabs[0];
        else if (event.key === "End") next = tabs[tabs.length - 1];
        if (next) {
          event.preventDefault();
          select(next);
          next.focus();
        }
      });
    });

    // Panels are rendered visible so the page works without JS; hide the rest now.
    const current = tabs.find((t) => t.getAttribute("aria-selected") === "true") || tabs[0];
    select(current);
  }

  /* ---- mobile nav ---- */
  const header = document.querySelector(".site-header");
  const toggle = header && header.querySelector(".nav-toggle");
  const setOpen = (open) => {
    if (!header || !toggle) return;
    header.setAttribute("data-open", String(open));
    toggle.setAttribute("aria-expanded", String(open));
    const labelOpen = toggle.dataset.labelOpen || "Close menu";
    const labelClosed = toggle.dataset.labelClosed || "Menu";
    toggle.setAttribute("aria-label", open ? labelOpen : labelClosed);
  };
  if (toggle) {
    toggle.addEventListener("click", () => {
      setOpen(header.getAttribute("data-open") !== "true");
    });
  }
  document.addEventListener("keydown", (event) => {
    if (event.key === "Escape") setOpen(false);
  });
  document.addEventListener("click", (event) => {
    if (!header || header.getAttribute("data-open") !== "true") return;
    if (!header.contains(event.target)) setOpen(false);
  });
  for (const link of qsa(".site-nav a")) {
    link.addEventListener("click", () => setOpen(false));
  }

  /* ---- scrollspy ---- */
  const links = qsa(".nav-link");
  const sections = links
    .map((link) => document.querySelector(link.getAttribute("href")))
    .filter(Boolean);
  if (sections.length && "IntersectionObserver" in window && links.length) {
    const visible = new Set();
    const observer = new IntersectionObserver(
      (entries) => {
        for (const entry of entries) {
          if (entry.isIntersecting) visible.add(entry.target.id);
          else visible.delete(entry.target.id);
        }
        let active = null;
        for (const section of sections) {
          if (visible.has(section.id)) {
            active = section.id;
            break;
          }
        }
        for (const link of links) {
          link.classList.toggle("on", active !== null && link.getAttribute("href") === `#${active}`);
        }
      },
      { rootMargin: "-45% 0px -50% 0px" },
    );
    for (const section of sections) observer.observe(section);
  }
})();
