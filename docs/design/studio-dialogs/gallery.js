const brickTexture = "assets/brick.png";
const upstreamImage = (name) => `assets/upstream/${name}.png`;
const workspaceProfiles = {
  Default: "workspace-bimcraft-clean",
  Rev: "workspace-rev-level-1",
};
const $ = (id) => document.getElementById(id),
  esc = (v) =>
    String(v ?? "").replace(
      /[<>&"']/g,
      (c) =>
        ({
          "<": "&lt;",
          ">": "&gt;",
          "&": "&amp;",
          '"': "&quot;",
          "'": "&#39;",
        })[c],
    );
const icons = {
  prefs:
    '<path d="M3 6h6m4 0h8M3 12h11m4 0h3M3 18h3m4 0h11"/><circle cx="11" cy="6" r="2"/><circle cx="16" cy="12" r="2"/><circle cx="8" cy="18" r="2"/>',
  table:
    '<rect x="3" y="4" width="18" height="16" rx="2"/><path d="M3 9h18M3 14h18M10 9v11"/>',
  files: '<path d="M3 7h7l2 2h9v10H3zM3 7V5h7l2 2h7"/>',
  cube: '<path d="m12 3 9 5-9 5-9-5 9-5Zm-9 5v9l9 5 9-5V8m-9 5v9"/>',
  prompt: '<circle cx="12" cy="12" r="9"/><path d="M12 7v5m0 3v1"/>',
  report: '<path d="M6 3h8l4 4v14H6zM14 3v5h4M9 12h6m-6 4h6"/>',
  x: '<path d="m6 6 12 12M18 6 6 18"/>',
};
const glyph = (k) =>
  '<svg class="glyph" viewBox="0 0 24 24" aria-hidden="true">' +
  icons[k] +
  "</svg>";
const q = new URLSearchParams(location.search),
  shot = q.has("shot"),
  store = new Map();
let current,
  theme = q.get("theme") === "dark" ? "dark" : "light",
  pageIndex = 0,
  showNative = false,
  open = true;
function part(d) {
  return d.group === "Family Editor" ? "Family Editor" : d.group;
}
function fieldHtml(f, i) {
  const [label, initial, kind = "text", source = ""] = f;
  const value = initial ?? "",
    l = esc(label),
    v = esc(value),
    id = "f" + i,
    attr = ' data-field="' + id + '"';
  if (kind === "check")
    return (
      '<label class="check"><input type="checkbox"' +
      attr +
      (value === true || /^(true|yes|on)$/i.test(String(value))
        ? " checked"
        : "") +
      ">" +
      l +
      "</label>"
    );
  let box;
  if (kind === "select") {
    const opts = Array.isArray(source)
      ? source
      : String(source).split("|").filter(Boolean);
    if (!opts.map(String).includes(String(value))) opts.unshift(value);
    box =
      "<select" +
      attr +
      ">" +
      opts
        .map(
          (x) =>
            "<option" +
            (String(x) === String(value) ? " selected" : "") +
            ">" +
            esc(x) +
            "</option>",
        )
        .join("") +
      "</select>";
  } else if (kind === "area") {
    box = "<textarea" + attr + ">" + v + "</textarea>";
  } else if (kind === "color" && /^#[a-f0-9]{6}$/i.test(value)) {
    box =
      '<span class="colortext"><input type="color" value="' +
      v +
      '"' +
      attr +
      "><span>" +
      v +
      "</span></span>";
  } else {
    box =
      "<input" +
      attr +
      ' value="' +
      v +
      '"' +
      (kind === "number" ? ' class="measure"' : "") +
      (kind === "read" ? " readonly" : "") +
      ">";
  }
  return '<label class="field"><span>' + l + "</span>" + box + "</label>";
}
function cell(v) {
  const s = String(v ?? "");
  return (
    (/^#[a-f0-9]{6}$/i.test(s)
      ? '<i class="chip" style="background:' + s + '"></i>'
      : "") + esc(s)
  );
}
const actionBtn = (v, type = "", cls = "") =>
  '<button type="button" class="' +
  cls +
  '" ' +
  type +
  ">" +
  esc(v) +
  "</button>";
function sectionHtml(s, d, si) {
  let h =
    '<section class="sect' +
    (s.columns ||
    s.text?.length > 185 ||
    s.fields?.some((x) => x[2] === "area") ||
    s.options?.length > 10
      ? " full"
      : "") +
    '"><h3>' +
    esc(s.title || "") +
    "</h3>";
  if (s.text) h += "<p>" + esc(s.text) + "</p>";
  if (s.fields)
    h += s.fields.map((f, fi) => fieldHtml(f, si + "-" + fi)).join("");
  if (s.options?.length) {
    h +=
      '<div class="choices">' +
      s.options
        .map(
          (v, j) =>
            '<label class="check"><input data-option="' +
            si +
            "-" +
            j +
            '" name="o' +
            si +
            '" type="' +
            (s.multiple ? "checkbox" : "radio") +
            '"' +
            ((
              Array.isArray(s.selected)
                ? s.selected.includes(j) || s.selected.includes(v)
                : s.selected === j || s.selected === v
            )
              ? " checked"
              : "") +
            ">" +
            esc(v) +
            "</label>",
        )
        .join("") +
      "</div>";
  }
  const object = d.id === "object-styles" && si === 0;
  if (
    s.columns?.length &&
    ((s.rows || []).length ||
      !s.tools?.length ||
      !s.columns.every((c) => ["Action", "Command"].includes(c)))
  ) {
    h +=
      '<div class="tablewrap"><table><thead><tr>' +
      s.columns.map((x) => "<th>" + esc(x) + "</th>").join("") +
      "</tr></thead><tbody>";
    h += (s.rows || [])
      .map(
        (r, ri) =>
          "<tr" +
          (s.selectable || object
            ? ' tabindex="0" data-row="' + si + "-" + ri + '"'
            : "") +
          (object && ri === 0 ? ' class="selected"' : "") +
          ">" +
          r
            .map(
              (v, ci) =>
                '<td class="' +
                (/^[-+]?\d/.test(v) ? "num" : "") +
                '">' +
                (object && ci > 0
                  ? '<i class="swatchline" style="height:' +
                    (ci === 1 ? 1 : 2) +
                    'px"></i>'
                  : "") +
                cell(v) +
                "</td>",
            )
            .join("") +
          "</tr>",
      )
      .join("");
    if (!s.rows?.length)
      h +=
        '<tr><td class="empty" colspan="' +
        s.columns.length +
        '">No items</td></tr>';
    h += "</tbody></table></div>";
  }
  if (s.tools?.length)
    h +=
      '<div class="toolbar">' +
      s.tools.map((x) => actionBtn(x, 'data-tool="' + esc(x) + '"')).join("") +
      "</div>";
  if (s.items?.length)
    h +=
      "<ul>" + s.items.map((o) => "<li>" + esc(o) + "</li>").join("") + "</ul>";
  if (si === 0 && ["revit-import", "opening", "installing"].includes(d.id))
    h += '<progress aria-label="Progress"></progress>';
  return h + "</section>";
}
const drawings = {
  dimension:
    '<path d="M16 74V42m114 32V42M16 55h114m-118 5 8-10m106 10 8-10"/><path opacity=".55" d="M16 84h114"/>',
  line: '<path d="M14 40h113m-113 15h113" stroke-width="1"/><path stroke-width="2.8" d="M14 70h113"/><path stroke-dasharray="8 3" d="M14 85h113"/>',
  pattern:
    '<defs><pattern id="patt" width="12" height="12" patternUnits="userSpaceOnUse"><path d="m-3 3 6-6m-3 15L12 0m-3 15 6-6"/></pattern></defs><rect x="14" y="23" width="114" height="80" fill="url(#patt)"/>',
};
function preview(k) {
  if (!k) return "";
  const image =
    k === "brick"
      ? '<img src="' + brickTexture + '" alt="Brick texture">'
      : '<svg viewBox="0 0 145 125" aria-hidden="true">' +
        (drawings[k] || drawings.line) +
        "</svg>";
  return '<aside class="visual"><h3>Preview</h3>' + image + "</aside>";
}
function msg(t) {
  const m = document.querySelector("#overlay .msg");
  if (m) m.textContent = t;
}
function closePreview() {
  open = false;
  drawScene();
}
function captureFields() {
  const s = {};
  document
    .querySelectorAll("#overlay [data-field],#overlay [data-option]")
    .forEach((el) => {
      const key = el.dataset.field || "o" + el.dataset.option;
      s[key] =
        el.type === "checkbox" || el.type === "radio" ? el.checked : el.value;
    });
  store.set(current.id + "/" + pageIndex, s);
}
function restoreFields() {
  const s = store.get(current.id + "/" + pageIndex) || {};
  document
    .querySelectorAll("#overlay [data-field],#overlay [data-option]")
    .forEach((el) => {
      const k = el.dataset.field || "o" + el.dataset.option;
      if (!(k in s)) return;
      if (el.type === "checkbox" || el.type === "radio") el.checked = s[k];
      else el.value = s[k];
    });
}
function renderSpecial(design) {
  const query = new URLSearchParams({
    dialog: design.id === "family-types" ? "family" : "material",
    theme,
  });
  const frame = document.createElement("iframe");
  frame.className = "special";
  frame.title = design.title;
  frame.src = `special/index.html?${query}`;
  $("overlay").replaceChildren(frame);
}
function drawScene() {
  const d = current,
    scene = $("scene"),
    overlay = $("overlay"),
    family = d.group === "Family Editor",
    p = d.pages[pageIndex] || d.pages[0],
    comp = d.kind === "transient" || d.kind === "nonmodal";
  scene.className = theme;
  overlay.className = comp ? "companion" : "";
  $("reference").hidden = !showNative;
  overlay.hidden = showNative;
  if (showNative) {
    $("reference").alt = "Native upstream " + d.title;
    $("reference").src = upstreamImage(d.native);
    return;
  }
  if (!open) {
    overlay.innerHTML =
      '<button class="reopen">Reopen ' + esc(d.title) + "</button>";
    overlay.querySelector("button").onclick = () => {
      open = true;
      drawScene();
    };
    return;
  }
  if (d.id === "materials" || d.id === "family-types") {
    renderSpecial(d);
    return;
  }
  if (d.id === "materials-upstream") {
    overlay.replaceChildren(
      renderUpstreamMaterials(theme, brickTexture, closePreview),
    );
    return;
  }
  let n = d.pages.length,
    hasTable = p.sections.some((s) => s.columns?.length > 2),
    scores = p.sections.reduce(
      (v, s) =>
        v +
        (s.fields?.length || 0) +
        (s.options?.length || 0) +
        (s.rows?.length ? Math.min(14, s.rows.length) : 0) +
        (s.items?.length || 0) +
        2,
      0,
    ),
    tall = n > 2 || scores > 35,
    wide = n > 1 || hasTable || scores > 30,
    k = p.preview || d.preview,
    grid =
      !k &&
      p.sections.length > 2 &&
      scores > 15 &&
      !["object-styles", "project-information"].includes(d.id);
  const cls = [
      "window",
      d.layout === "prompt"
        ? "prompt"
        : wide
          ? "wide"
          : scores < 12
            ? "compact"
            : "",
      tall ? "large" : "",
      k ? "with-preview" : "",
      comp ? d.kind : "",
      d.id === "object-styles" ? "objectwindow" : "",
    ].join(" "),
    nav =
      n > 1
        ? '<nav class="pagebar" aria-label="Dialog pages">' +
          d.pages
            .map((x, i) =>
              actionBtn(
                x.name,
                'data-pg="' +
                  i +
                  '" aria-current="' +
                  (i === pageIndex ? "page" : "false") +
                  '"',
                i === pageIndex ? "active" : "",
              ),
            )
            .join("") +
          "</nav>"
        : "";
  const primary =
    d.actions.find((a) =>
      /^(OK|Save|Open View|Recover|Create|Run|Import|Continue|Print|Export|Replace|Yes)$/i.test(
        a,
      ),
    ) || (d.actions.length === 1 ? d.actions[0] : null);
  overlay.innerHTML =
    '<div class="' +
    cls +
    '" data-design="' +
    d.id +
    '" role="dialog" aria-label="' +
    esc(d.title) +
    '"><header class="bar"><span class="titleglyph">' +
    glyph(
      d.layout === "prompt"
        ? "prompt"
        : family
          ? "cube"
          : hasTable
            ? "table"
            : d.layout === "report"
              ? "report"
              : d.group.includes("files")
                ? "files"
                : "prefs",
    ) +
    "</span><h2>" +
    esc(d.title) +
    "</h2>" +
    (d.actions.length || comp
      ? '<button class="cross" aria-label="Close preview">' +
        glyph("x") +
        "</button>"
      : "") +
    '</header><div class="inside">' +
    nav +
    '<div class="body' +
    (grid ? " grid" : "") +
    '">' +
    p.sections.map((s, i) => sectionHtml(s, d, i)).join("") +
    "</div>" +
    preview(k) +
    "</div>" +
    (d.actions.length
      ? '<footer class="foot"><span class="msg" role="status"></span>' +
        d.actions
          .map((a) =>
            actionBtn(
              a.replaceAll("{n}", "0"),
              'data-act="' + esc(a) + '"',
              a === primary ? "primary" : "",
            ),
          )
          .join("") +
        "</footer>"
      : "") +
    "</div>";
  restoreFields();
  overlay.onclick = (e) => {
    const b = e.target.closest("button,tr[data-row]");
    if (!b) return;
    if (b.hasAttribute("data-pg")) {
      captureFields();
      pageIndex = +b.dataset.pg;
      drawScene();
      return;
    }
    if (b.matches(".cross")) {
      closePreview();
      return;
    }
    if (b.dataset.row) {
      const tbody = b.parentElement;
      tbody
        .querySelectorAll("tr")
        .forEach((r) => r.classList.toggle("selected", r === b));
      if (d.id === "object-styles") {
        const selection = overlay.querySelectorAll(".sect")[1];
        selection.querySelector("h3").textContent =
          "Selected category · " + b.cells[0].textContent;
        selection
          .querySelectorAll("select")
          .forEach((s, i) => (s.value = b.cells[i + 1].textContent));
      }
      return;
    }
    if (b.dataset.act) {
      if (/^(cancel|close|ok|dismiss)$/i.test(b.dataset.act)) {
        if (/^ok$/i.test(b.dataset.act)) captureFields();
        closePreview();
        return;
      }
      captureFields();
      msg(
        b.dataset.act === "Apply"
          ? "Applied in preview."
          : b.dataset.act + " selected in preview.",
      );
      return;
    }
    if (b.dataset.tool) msg(b.dataset.tool + " selected in preview.");
  };
  overlay.oninput = (e) => {
    if (e.target.type === "color" && e.target.nextElementSibling)
      e.target.nextElementSibling.textContent = e.target.value;
    if (d.id === "object-styles" && e.target.matches("select")) {
      const selected = overlay.querySelector("tr.selected");
      if (selected) {
        const selects = [...overlay.querySelectorAll(".sect select")];
        selected.cells[selects.indexOf(e.target) + 1].lastChild.textContent =
          e.target.value;
      }
    }
  };
  overlay.onkeydown = (e) => {
    if (
      e.target.matches("tr[data-row]") &&
      (e.key === "Enter" || e.key === " ")
    ) {
      e.preventDefault();
      e.target.click();
    }
  };
}
function describe() {
  const d = current;
  $("name").textContent = d.title;
  $("eyebrow").textContent = part(d) + " / " + d.context;
  $("rationale").textContent = d.summary;
  $("variants").innerHTML = (d.variants || [])
    .map((v) => "<li>" + esc(v) + "</li>")
    .join("");
  $("fileLink").textContent = d.sourceLabel;
  $("fileLink").href = d.url;
  $("revision").textContent = d.revisionLabel;
  $("versions").hidden = !d.native;
  $("native").classList.toggle("chosen", showNative);
  $("native").setAttribute("aria-pressed", showNative);
  $("after").classList.toggle("chosen", !showNative);
  $("after").setAttribute("aria-pressed", !showNative);
  $("theme").textContent = theme === "dark" ? "Light theme" : "Dark theme";
  $("theme").setAttribute("aria-pressed", theme === "dark");
}
function renderList() {
  const needle = $("search").value.toLowerCase().trim(),
    group = $("collection").value,
    filtered = designs.filter(
      (d) =>
        (!group || part(d) === group) &&
        (!needle ||
          (d.title + " " + d.context + " " + d.sourceId + " " + d.group)
            .toLowerCase()
            .includes(needle)),
    );
  $("count").textContent = filtered.length + " / " + designs.length;
  const groups = [...new Set(filtered.map(part))];
  $("list").innerHTML =
    groups
      .map(
        (g) =>
          "<h3>" +
          esc(g) +
          "</h3>" +
          filtered
            .filter((d) => part(d) === g)
            .map(
              (d) =>
                '<button data-id="' +
                d.id +
                '" class="' +
                (d.id === current.id ? "chosen" : "") +
                '">' +
                esc(d.title) +
                (designs.filter((o) => o.title === d.title).length > 1
                  ? "<small>" + esc(d.context) + "</small>"
                  : "") +
                "</button>",
            )
            .join(""),
      )
      .join("") || "<p>No matching dialogs.</p>";
}
function openDesign(id, t = theme, p = 0) {
  current = designs.find((d) => d.id === id) || designs[0];
  theme = t;
  pageIndex = Math.max(0, Math.min(+p || 0, current.pages.length - 1));
  showNative = false;
  open = true;
  $("overlay").onclick = null;
  $("overlay").oninput = null;
  $("overlay").onkeydown = null;
  describe();
  if (!shot) {
    renderList();
    history.replaceState(null, "", "#" + current.id);
  }
  drawScene();
  scaleStage();
  return current.id;
}
window.openDesign = openDesign;
function scaleStage() {
  const stage = $("stage"),
    s = Math.min(stage.clientWidth / 1440, stage.clientHeight / 900);
  $("scene").style.transform = "scale(" + s + ")";
  $("scene").style.left = (stage.clientWidth - 1440 * s) / 2 + "px";
  $("scene").style.top = (stage.clientHeight - 900 * s) / 2 + "px";
}
$("collection").innerHTML =
  '<option value="">All collections</option>' +
  [...new Set(designs.map(part))]
    .sort()
    .map((c) => "<option>" + esc(c) + "</option>")
    .join("");
$("search").oninput = renderList;
$("collection").onchange = renderList;
$("list").onclick = (e) => {
  const b = e.target.closest("button[data-id]");
  if (b) openDesign(b.dataset.id);
};
$("theme").onclick = () => {
  if (open && !showNative) captureFields();
  theme = theme === "light" ? "dark" : "light";
  describe();
  drawScene();
};
$("desk").onclick = () => {
  const url = new URL(location.href);
  url.search = new URLSearchParams({
    shot: current.id,
    theme,
    page: pageIndex,
  });
  url.hash = "";
  window.open(url, "_blank", "noopener");
};
$("after").onclick = () => {
  showNative = false;
  describe();
  drawScene();
};
window.addEventListener("message", (e) => {
  if (
    e.source === document.querySelector(".special")?.contentWindow &&
    e.data === "studio-close"
  )
    closePreview();
});
document.addEventListener("keydown", (e) => {
  if (
    e.key === "Escape" &&
    !$("compare").open &&
    open &&
    current.actions?.length &&
    !showNative
  )
    closePreview();
});
$("native").onclick = () => {
  if (open && !showNative) captureFields();
  showNative = true;
  describe();
  drawScene();
};
function nativeProfile(p) {
  $("upImage").src = upstreamImage(workspaceProfiles[p]);
  $("upCaption").textContent =
    p === "Rev"
      ? "Rev profile selected in Settings. The discipline ribbon sits above the plan. Properties and Project Browser share the right side."
      : "BIMCraft profile with fresh preferences. Tools sit to the left of the plan, and Inspector and Navigator share the right side.";
  $("compare")
    .querySelectorAll("[data-profile]")
    .forEach((b) => b.classList.toggle("chosen", b.dataset.profile === p));
}
$("upstream").onclick = () => {
  nativeProfile("Default");
  $("compare").showModal();
};
$("compare").onclick = (e) => {
  if (e.target.dataset.profile) nativeProfile(e.target.dataset.profile);
};
$("closeUp").onclick = () => $("compare").close();
new ResizeObserver(scaleStage).observe($("stage"));
if (shot) document.body.classList.add("shot");
openDesign(
  q.get("shot") || location.hash.slice(1) || "settings",
  theme,
  q.get("page"),
);
