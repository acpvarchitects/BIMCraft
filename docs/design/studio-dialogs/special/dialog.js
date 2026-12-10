const shapes = {
  layers: '<path d="m3 8 9-5 9 5-9 5-9-5Zm0 4 9 5 9-5M3 16l9 5 9-5"/>',
  types:
    '<rect x="4" y="4" width="16" height="16" rx="1"/><path d="M4 9h16M10 9v11m5-7h2m-2 4h2M7 6.5h.1"/>',
  cube: '<path d="M12 3 3.8 7.5v9L12 21l8.2-4.5v-9L12 3Zm0 18v-9M3.8 7.5 12 12l8.2-4.5"/>',
  x: '<path d="m6 6 12 12m0-12L6 18"/>',
  search: '<circle cx="10.5" cy="10.5" r="5.5"/><path d="m15 15 4.5 4.5"/>',
  plus: '<path d="M12 5v14M5 12h14"/>',
  edit: '<path d="m6 15 10-10a1.5 1.5 0 0 1 2 0l1 1a1.5 1.5 0 0 1 0 2L9 18l-4 1 1-4Zm8-8 3 3"/>',
  trash: '<path d="M4.5 7h15M9 7V4h6v3m3 0-1 13H7L6 7m4 4v5m4-5v5"/>',
  down: '<path d="m6 9 6 6 6-6"/>',
  check: '<path d="m5 12 4 4L19 6"/>',
  star: '<path d="m12 3 2.7 5.5 6.1.9-4.4 4.2 1 6.1-5.4-2.9-5.4 2.9 1-6.1-4.4-4.2 6.1-.9L12 3Z"/>',
  up: '<path d="M12 19V5m-5 5 5-5 5 5"/>',
  moveDown: '<path d="M12 5v14m-5-5 5 5 5-5"/>',
  sortUp: '<path d="M7 19V5m-3 3 3-3 3 3m3-2h6m-6 5h4m-4 5h2"/>',
  sortDown: '<path d="M7 5v14m-3-3 3 3 3-3m3-10h6m-6 5h4m-4 5h2"/>',
  fx: '<path d="M3 20h1c2 0 2.5-2 2.8-4l1.2-8c.3-2 1.3-4 3.2-4H13M5 10h7m1 3 6 7m0-7-6 7"/>',
};

const app = document.querySelector("#app");
const editDialog = document.querySelector("#edit-dialog");
const editForm = document.querySelector("#edit-form");
const route = new URLSearchParams(location.search);
const familyMode = route.get("dialog") === "family";
if (route.get("theme") === "dark")
  document.documentElement.dataset.theme = "dark";

const icon = (name) =>
  `<svg class="symbol" aria-hidden="true" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.65" stroke-linecap="round" stroke-linejoin="round">${shapes[name]}</svg>`;
const html = (string) =>
  String(string ?? "").replace(
    /[&<>"']/g,
    (char) =>
      ({
        "&": "&amp;",
        "<": "&lt;",
        ">": "&gt;",
        '"': "&quot;",
        "'": "&#39;",
      })[char],
  );
const options = (items, selected) =>
  items
    .map(
      (item) =>
        `<option${item === selected ? " selected" : ""}>${html(item)}</option>`,
    )
    .join("");
const button = (action, label, glyph = "", extra = "") =>
  `<button class="button" data-action="${action}" ${extra}>${glyph ? icon(glyph) : ""}${label}</button>`;
const tool = (action, label, glyph, extra = "") =>
  `<button class="icon-button ${extra}" data-action="${action}" title="${label}" aria-label="${label}">${icon(glyph)}</button>`;
const search = (id, placeholder) =>
  `<label class="search" aria-label="${placeholder}">${icon("search")}<input id="${id}" class="field" type="search" placeholder="${placeholder}"></label>`;
const footerMessage = '<p class="message" aria-live="polite"></p>';

function shell(title, glyph, body, footer, additionalClass = "") {
  app.innerHTML = `<section class="shell ${additionalClass}" role="dialog" aria-modal="true" aria-labelledby="dialog-title">
    <header class="shell-header">
      <span class="title-icon">${icon(glyph)}</span>
      <h1 id="dialog-title">${title}</h1>
      ${tool("close", "Close", "x", "close-button")}
    </header>
    ${body}
    <footer class="shell-footer">${footerMessage}${footer}</footer>
  </section>`;
}

function message(text) {
  app.querySelector(".message").textContent = text;
}

function promptFields(title, fields, submit, confirmText = "OK") {
  editForm.innerHTML = `<h2 id="edit-title">${title}</h2><div class="edit-fields">${fields}</div>
    <div class="edit-actions"><button type="button" class="button" id="stop-edit">Cancel</button>
    <button class="button primary">${confirmText}</button></div>`;
  editForm.querySelector("#stop-edit").onclick = () => editDialog.close();
  editForm.onsubmit = (event) => {
    event.preventDefault();
    if (submit(new FormData(editForm)) !== false) editDialog.close();
  };
  editDialog.showModal();
}

const materialDefaults = [
  ["Brick", "#b25c46", "Brick", "Brick", "Brick"],
  ["Ceramic tile", "#dedcd2", "Solid Fill", "Square Grid", "Tile"],
  ["Concrete", "#bcbcb6", "Concrete", "None", "Concrete"],
  ["Concrete block", "#b0b0aa", "Crosshatch", "None", "Block"],
  ["Copper", "#b87333", "Solid Fill", "None", "Metal"],
  ["Fabric", "#b0a088", "None", "None", "Fabric"],
  ["Glass", "#a6c8e4", "None", "None", "None", 70],
  ["Gypsum board", "#f2f2ee", "None", "None", "None"],
  ["Insulation", "#e8d68c", "Insulation", "None", "Insulation"],
  ["Membrane", "#46464a", "Solid Fill", "None", "None"],
  ["Metal", "#96989e", "Solid Fill", "None", "Metal"],
  ["Plaster", "#eeeae0", "None", "None", "Plaster"],
  ["Porcelain", "#f4f4f0", "None", "None", "None"],
  ["PVC", "#e2e2d6", "Solid Fill", "None", "None"],
  ["Roof tiles", "#aa5640", "Solid Fill", "Horizontal", "Roof Tiles"],
  ["Screed", "#cec8bc", "Concrete", "None", "Concrete"],
  ["Timber", "#c49a66", "Diagonal", "Horizontal", "Boards"],
];
const makeMaterial = ([
  name,
  color,
  cut,
  surface,
  texture,
  transparency = 0,
]) => ({
  name,
  color,
  cut,
  surface,
  texture,
  transparency,
  tileWidth: name === "Brick" ? "900 mm" : "1000 mm",
  tileHeight: name === "Brick" ? "600 mm" : "1000 mm",
  angle: "0°",
  across: "0 mm",
  up: "0 mm",
});
let materials = materialDefaults.map(makeMaterial);
let material = materials.find((item) => item.name === "Brick");
const favoriteMaterials = new Set();
let libraryScope = "project";
let projectMaterial = material;
const patterns = [
  "None",
  "Solid Fill",
  "Diagonal",
  "Crosshatch",
  "Horizontal",
  "Vertical",
  "Square Grid",
  "Brick",
  "Concrete",
  "Insulation",
];
const textures = [
  "None",
  "Brick",
  "Block",
  "Boards",
  "Concrete",
  "Plaster",
  "Tile",
  "Roof Tiles",
  "Fabric",
  "Metal",
  "Insulation",
  "Picture…",
];

function openMaterials() {
  shell(
    "Materials",
    "layers",
    `<div class="material-body">
    <aside class="material-library" aria-label="Material library">
      <h2>Material library</h2>
      <div class="tabs" role="tablist" aria-label="Material source">
        <button role="tab" id="project-tab" aria-selected="true" aria-controls="material-list" data-action="project">Project</button>
        <button role="tab" id="favorites-tab" aria-selected="false" aria-controls="material-list" data-action="favorites">Favorites</button>
      </div>
      ${search("material-search", "Search materials")}
      <div class="material-list" id="material-list" role="tabpanel" aria-labelledby="project-tab"></div>
      <div class="library-actions">${button("material-new", "New", "plus")}${button("material-delete", "Delete", "trash")}</div>
    </aside>
    <section class="material-settings" aria-label="Material properties" id="material-settings"></section>
    <aside class="material-preview" aria-label="Material preview">
      <h2>Preview</h2>
      <div class="preview-visual">
        <div class="preview-grid" aria-hidden="true"></div>
        <div id="material-cube" class="material-cube" role="img" aria-label="Concrete preview">
          <div class="cube-shadow"></div><div class="cube-face top"></div>
          <div class="cube-face left"></div><div class="cube-face right"></div>
        </div>
        <div id="preview-caption" class="preview-caption">3D appearance</div>
      </div>
      <div class="patterns-preview">
        <figure><div id="cut-preview" class="pattern-chip"></div><figcaption>Cut Pattern</figcaption></figure>
        <figure><div id="surface-preview" class="pattern-chip"></div><figcaption>Surface Pattern</figcaption></figure>
      </div>
    </aside>
  </div>`,
    `<button class="button" data-action="material-save-favorite">${icon("star")}Save to Favorites</button>
   <button class="button primary" data-action="close">Close</button>`,
    "materials",
  );
  renderMaterialList();
  renderSettings();
}

function currentMaterialList() {
  const query = document
    .querySelector("#material-search")
    .value.trim()
    .toLowerCase();
  return materials.filter(
    (item) =>
      item.name.toLowerCase().includes(query) &&
      (libraryScope === "project" || favoriteMaterials.has(item)),
  );
}

function renderMaterialList() {
  const list = document.querySelector("#material-list");
  const entries = currentMaterialList();
  list.setAttribute("aria-labelledby", `${libraryScope}-tab`);
  list.innerHTML =
    entries
      .map(
        (item) => `<button class="material-item" data-action="material-pick"
    data-index="${materials.indexOf(item)}" aria-current="${item === material}">
    <span class="swatch" style="background-color:${item.color}"></span><span>${html(item.name)}</span>
    ${item === material ? icon("check") : ""}</button>`,
      )
      .join("") ||
    `<p class="empty">${libraryScope === "favorites" && !favoriteMaterials.size ? "No favorite materials." : "No matching materials."}</p>`;
}

const patternClass = (value) =>
  ({
    "Solid Fill": "solid",
    "Square Grid": "grid",
  })[value] || value.toLowerCase();

function renderSettings() {
  const settings = document.querySelector("#material-settings");
  settings.innerHTML = material
    ? `
    <h2>Material properties</h2>
    <label class="property">Name<input class="field" data-material="name" value="${html(material.name)}"></label>
    <section class="field-group"><h3>Graphics</h3>
      <label class="property">Color<span class="field color-field"><input type="color" data-material="color" value="${material.color}"><span id="color-hex">${material.color.toUpperCase()}</span></span></label>
      <label class="property">Transparency<span class="range-field"><input type="range" min="0" max="100" step="1" data-material="transparency" value="${material.transparency}"><output id="transparency-value">${material.transparency}%</output></span></label>
      <label class="property">Cut Pattern<span class="pattern-field"><select class="field" data-material="cut">${options(patterns, material.cut)}</select><i class="pattern-chip ${patternClass(material.cut)}" aria-hidden="true"></i></span></label>
      <label class="property">Surface Pattern<span class="pattern-field"><select class="field" data-material="surface">${options(patterns, material.surface)}</select><i class="pattern-chip ${patternClass(material.surface)}" aria-hidden="true"></i></span></label>
    </section>
    <section class="field-group texture-row"><h3>Texture</h3>
      <label class="property">Texture<select class="field" data-material="texture">${options(textures, material.texture)}</select></label>
      ${
        material.texture === "None"
          ? ""
          : `
        <div class="texture-pair">${textureField("Tile Width", "tileWidth")}${textureField("Tile Height", "tileHeight")}</div>
        <label class="property">Texture Angle<input class="field" data-material="angle" value="${html(material.angle)}"></label>
        <div class="texture-pair">${textureField("Texture Offset Across", "across")}${textureField("Texture Offset Up", "up")}</div>`
      }
    </section>`
    : '<p class="empty">No material selected.</p>';
  app.querySelector("[data-action=material-delete]").disabled = !material;
  app.querySelector("[data-action=material-save-favorite]").disabled =
    !material;
  renderMaterialPreview();
}

function textureField(label, name) {
  return `<label>${label}<input class="field" data-material="${name}" value="${html(material[name])}"></label>`;
}

function renderMaterialPreview() {
  const cube = document.querySelector("#material-cube");
  cube.hidden = !material;
  if (!material) return;
  cube.setAttribute("aria-label", `${material.name} preview`);
  cube.style.setProperty("--material-color", material.color);
  cube.style.setProperty(
    "--preview-opacity",
    Math.max(0.16, 1 - material.transparency / 100),
  );
  const texture =
    material.texture === "Concrete"
      ? 'url("../assets/concrete.png")'
      : material.texture === "Brick"
        ? 'url("../assets/brick.png")'
        : material.picture && material.texture === "Picture…"
          ? `url("${material.picture}")`
          : "none";
  cube.style.setProperty("--material-image", texture);
  document.querySelector("#cut-preview").className =
    `pattern-chip ${patternClass(material.cut)}`;
  document.querySelector("#surface-preview").className =
    `pattern-chip ${patternClass(material.surface)}`;
}

function switchLibrary(scope) {
  libraryScope = scope;
  for (const tab of app.querySelectorAll("[role=tab]")) {
    tab.setAttribute("aria-selected", tab.dataset.action === scope);
  }
  const first = currentMaterialList()[0];
  if (scope === "favorites" && !favoriteMaterials.has(material))
    material = first;
  if (scope === "project")
    material = materials.includes(projectMaterial) ? projectMaterial : first;
  renderMaterialList();
  renderSettings();
}

const groups = [
  "Constraints",
  "Construction",
  "Graphics",
  "Materials and Finishes",
  "Dimensions",
  "Identity Data",
  "Text",
  "Visibility",
  "Electrical",
  "Mechanical",
  "Plumbing",
  "Structural",
  "Data",
  "Other",
];
let parameters = [
  { name: "Width", group: "Dimensions", kind: "Length", lockable: false },
  { name: "Height", group: "Dimensions", kind: "Length", formula: "Width / 2" },
  { name: "Depth", group: "Dimensions", kind: "Length", lockable: false },
  { name: "Show Top", group: "Visibility", kind: "Yes/No" },
  { name: "Note", group: "Other", kind: "Text", instance: true, value: "dry" },
];
let types = [
  {
    name: "A",
    values: {
      Width: "1000 mm",
      Height: "500 mm",
      Depth: "600 mm",
      "Show Top": true,
    },
  },
  {
    name: "B",
    values: {
      Width: "600 mm",
      Height: "300 mm",
      Depth: "600 mm",
      "Show Top": true,
    },
  },
];
let typeIndex = 0;
let selectedName = "Width";
const collapsed = new Set();
let lastApplied = null;

function openFamily() {
  shell(
    "Family Types",
    "types",
    `<div class="family-body">
    <div class="type-bar">
      <label for="type-select" class="type-label">Type name</label>
      <select id="type-select" class="field">${options(
        types.map((type) => type.name),
        types[typeIndex].name,
      )}</select>
      ${button("type-new", "New Type", "plus")}${button("type-rename", "Rename Type", "edit")}${button("type-delete", "Delete Type", "trash")}
      <p class="family-name">${icon("cube")}Cabinet</p>
    </div>
    <div class="family-editor">
      <section class="family-fields" aria-label="Family parameter editor">
        <div class="family-search">
          ${search("parameter-search", "Search parameters")}
          <span class="count" id="parameter-count"></span>
        </div>
        <div class="parameter-scroll">
          <table class="parameters" aria-label="Family parameters">
            <colgroup><col><col><col><col></colgroup>
            <thead><tr><th scope="col">Parameter</th><th scope="col">Value</th><th scope="col">Formula</th><th scope="col" class="lock-cell">Lock</th></tr></thead>
          </table>
        </div>
        <div class="parameter-actions">
          ${button("parameter-new", "New Parameter", "plus")}
          ${button("parameter-edit", "Edit Parameter", "edit")}
          ${button("parameter-delete", "Delete Parameter", "trash")}
          <i class="tools-divider"></i>${tool("parameter-up", "Move Up", "up")}${tool("parameter-down", "Move Down", "moveDown")}
          <i class="tools-divider"></i>${tool("sort-up", "Ascending", "sortUp")}${tool("sort-down", "Descending", "sortDown")}
        </div>
      </section>
      <aside class="family-preview" aria-label="Type preview">
        <h2>Type preview</h2>
        <div class="family-visual" id="family-visual"></div>
        <p class="family-caption">Axonometric</p>
      </aside>
    </div>
  </div>`,
    `<button class="button" data-action="apply">Apply</button>
  <button class="button" data-action="cancel">Cancel</button><button class="button primary" data-action="ok">OK</button>`,
    "family",
  );
  lastApplied = snapshotFamily();
  renderParameters();
}

function snapshotFamily() {
  return structuredClone({ types, parameters, typeIndex });
}

function renderTypeOptions() {
  document.querySelector("#type-select").innerHTML = options(
    types.map((type) => type.name),
    types[typeIndex].name,
  );
  renderParameters();
}

function renderParameters() {
  const table = document.querySelector(".parameters");
  const query = document
    .querySelector("#parameter-search")
    .value.trim()
    .toLowerCase();
  const visible = parameters.filter((parameter) =>
    parameter.name.toLowerCase().includes(query),
  );
  table.querySelectorAll("tbody").forEach((part) => part.remove());
  table.insertAdjacentHTML(
    "beforeend",
    groups
      .map((group) => {
        const rows = visible.filter((parameter) => parameter.group === group);
        if (!rows.length) return "";
        const isOpen = !collapsed.has(group);
        return `<tbody aria-label="${group}"><tr class="group"><td colspan="4">
      <button class="group-toggle" data-action="parameter-group" data-group="${group}" aria-expanded="${isOpen}">${icon("down")}${group}</button>
      </td></tr>${isOpen ? rows.map(parameterRow).join("") : ""}</tbody>`;
      })
      .join("") ||
      '<tbody><tr><td colspan="4"><p class="empty">Nothing matches the search.</p></td></tr></tbody>',
  );
  document.querySelector("#parameter-count").textContent =
    `${visible.length} parameter${visible.length === 1 ? "" : "s"}`;
  const selected = parameters.find(
    (parameter) => parameter.name === selectedName,
  );
  const siblings = parameters.filter(
    (parameter) => parameter.group === selected?.group,
  );
  const siblingIndex = siblings.indexOf(selected);
  app.querySelector("[data-action=parameter-edit]").disabled = !selected;
  app.querySelector("[data-action=parameter-delete]").disabled = !selected;
  app.querySelector("[data-action=parameter-up]").disabled = siblingIndex <= 0;
  app.querySelector("[data-action=parameter-down]").disabled =
    siblingIndex < 0 || siblingIndex === siblings.length - 1;
  renderFamilyPreview();
}

function renderFamilyPreview() {
  const dimension = (name, fallback) => {
    const parameter = parameters.find((row) => row.name === name);
    const value = parameter ? parameterValue(parameter) : "";
    const size = parseFloat(value);
    return {
      value: value || "—",
      size: Number.isFinite(size) && size > 0 ? size : fallback,
    };
  };
  const width = dimension("Width", 1000);
  const height = dimension("Height", 500);
  const depth = dimension("Depth", 600);
  const fit = Math.min(
    196 / (width.size + depth.size),
    137 / ((width.size + depth.size) * 0.54 + height.size),
  );
  const originX = 140 - ((width.size - depth.size) * fit) / 2;
  const originY =
    148 + (width.size + depth.size) * fit * 0.27 + (height.size * fit) / 2;
  const project = ([x, y, z]) => [
    originX + (x - y) * fit,
    originY - ((x + y) * 0.54 + z) * fit,
  ];
  const fmt = (point) =>
    project(point)
      .map((coord) => coord.toFixed(2))
      .join(",");
  const [w, d, h] = [width.size, depth.size, height.size];
  const polygon = (points, className) =>
    `<polygon class="${className}" points="${points.map(fmt).join(" ")}"/>`;
  const edge = (start, end) => `<path d="M${fmt(start)} ${fmt(end)}"/>`;
  const measure = (
    name,
    value,
    start,
    end,
    extensionStart,
    extensionEnd,
    dx,
    dy,
  ) => {
    const mid = start.map((value, i) => (value + end[i]) / 2);
    const [cx, cy] = project(mid);
    const current = name === selectedName ? " current" : "";
    return `<g class="iso-measure${current}">
      ${edge(extensionStart, start)}${edge(extensionEnd, end)}${edge(start, end)}
      <text x="${cx + dx}" y="${cy + dy}" text-anchor="${dx > 15 ? "start" : "middle"}">${html(value)}</text>
    </g>`;
  };
  const grid = [];
  for (const offset of [-1, 0, 1, 2, 3, 4, 5]) {
    const x = (offset * w) / 4;
    const y = (offset * d) / 4;
    grid.push(
      edge([x, -d * 0.35, 0], [x, d * 1.23, 0]),
      edge([-w * 0.33, y, 0], [w * 1.22, y, 0]),
    );
  }
  app.querySelector("#family-visual").innerHTML =
    `<svg viewBox="0 0 280 294" role="img"
    aria-label="Cabinet dimensions, width ${html(width.value)}, height ${html(height.value)}, depth ${html(depth.value)}">
    <g class="iso-grid">${grid.join("")}</g>
    ${polygon(
      [
        [0, 0, 0],
        [w, 0, 0],
        [w, 0, h],
        [0, 0, h],
      ],
      "iso-right",
    )}
    ${polygon(
      [
        [0, 0, 0],
        [0, d, 0],
        [0, d, h],
        [0, 0, h],
      ],
      "iso-left",
    )}
    ${polygon(
      [
        [0, 0, h],
        [w, 0, h],
        [w, d, h],
        [0, d, h],
      ],
      "iso-top",
    )}
    ${measure("Width", width.value, [0, -d * 0.25, -d * 0.26], [w, -d * 0.25, -d * 0.26], [0, -d * 0.04, -d * 0.03], [w, -d * 0.04, -d * 0.03], 4, 14)}
    ${measure("Depth", depth.value, [-w * 0.12, 0, -w * 0.15], [-w * 0.12, d, -w * 0.15], [-w * 0.02, 0, -w * 0.02], [-w * 0.02, d, -w * 0.02], -5, 14)}
    ${measure("Height", height.value, [w + d * 0.16, -d * 0.2, 0], [w + d * 0.16, -d * 0.2, h], [w + d * 0.03, -d * 0.025, 0], [w + d * 0.03, -d * 0.025, h], 5, -6)}
  </svg>`;
}

function parameterRow(parameter) {
  const { name, instance, kind, formula, lockable } = parameter;
  const safeName = html(name);
  const value = parameterValue(parameter);
  const label = `aria-label="Parameter Value ${safeName}" data-value="${safeName}"`;
  let input;
  if (formula) {
    input = `<div class="computed"><input class="field readonly" ${label} value="${html(value)}" readonly>${icon("fx")}</div>`;
  } else if (kind === "Yes/No") {
    input = `<input type="checkbox" ${label} ${value ? "checked" : ""}>`;
  } else if (kind === "Material") {
    input = `<select class="field" ${label}>${options(["(none)", ...materials.map((item) => item.name)], value)}</select>`;
  } else {
    input = `<input class="field" ${label} value="${html(value)}">`;
  }
  return `<tr class="parameter${name === selectedName ? " is-selected" : ""}">
    <td class="name-cell"><button class="parameter-name" data-action="parameter-pick" data-name="${safeName}" aria-pressed="${name === selectedName}">${safeName}${instance ? "<span>(default)</span>" : ""}</button></td>
    <td>${input}</td>
    <td><input class="field formula" aria-label="Parameter Formula ${safeName}" data-formula="${safeName}" value="${html(formula)}" ${kind === "Text" ? "disabled" : ""}></td>
    <td class="lock-cell"><input aria-label="Lock ${safeName}" data-lock="${safeName}" type="checkbox" ${lockable && !formula ? "" : "disabled"} ${parameter.lock ? "checked" : ""}></td>
  </tr>`;
}

function parameterValue(parameter) {
  const typeValues = types[typeIndex].values;
  const plain = parameter.instance
    ? parameter.value
    : typeValues[parameter.name];
  if (!parameter.formula) return plain ?? "";
  const match = parameter.formula
    .trim()
    .match(/^(.+?)\s*([*/+-])\s*(\d+(?:\.\d+)?)$/);
  const operand = match && parseFloat(typeValues[match[1]]);
  if (!match || !Number.isFinite(operand)) return plain ?? "";
  const number = Number(match[3]);
  const result = {
    "/": operand / number,
    "*": operand * number,
    "+": operand + number,
    "-": operand - number,
  }[match[2]];
  return Number.isFinite(result)
    ? `${result}${parameter.kind === "Length" ? " mm" : ""}`
    : (plain ?? "");
}

function editType(isNew) {
  const current = types[typeIndex];
  const nextName = isNew ? `${current.name} 2` : current.name;
  promptFields(
    isNew ? "New Type" : "Rename Type",
    `<label>Name<input class="field" name="name" value="${html(nextName)}" required autofocus></label>`,
    (data) => {
      const name = data.get("name").trim();
      if (
        !name ||
        types.some((type) => (isNew || type !== current) && type.name === name)
      ) {
        const input = editForm.elements.name;
        input.setCustomValidity("Enter a unique type name.");
        input.oninput = () => input.setCustomValidity("");
        input.reportValidity();
        return false;
      }
      if (isNew) {
        types.push({ name, values: structuredClone(current.values) });
        typeIndex = types.length - 1;
      } else {
        current.name = name;
      }
      renderTypeOptions();
    },
  );
}

function editParameter(isNew) {
  const current = parameters.find(
    (parameter) => parameter.name === selectedName,
  );
  const seed = isNew
    ? { name: "", group: "Dimensions", kind: "Length" }
    : current;
  if (!seed) return;
  promptFields(
    isNew ? "New Parameter" : "Edit Parameter",
    `
    <label>Name<input class="field" name="name" value="${html(seed.name)}" required autofocus></label>
    <label>Data Type<select class="field" name="kind">${options(["Length", "Number", "Text", "Yes/No", "Material"], seed.kind)}</select></label>
    <label>Group<select class="field" name="group">${options(groups, seed.group)}</select></label>
    <label class="edit-check"><input type="checkbox" name="instance" ${seed.instance ? "checked" : ""}>Instance</label>`,
    (data) => {
      const name = data.get("name").trim();
      if (
        !name ||
        parameters.some(
          (parameter) =>
            (isNew || parameter !== current) && parameter.name === name,
        )
      ) {
        const input = editForm.elements.name;
        input.setCustomValidity("Enter a unique parameter name.");
        input.oninput = () => input.setCustomValidity("");
        input.reportValidity();
        return false;
      }
      if (!isNew && current.name !== name) {
        for (const type of types) {
          type.values[name] = type.values[current.name];
          delete type.values[current.name];
        }
      }
      Object.assign(seed, {
        name,
        kind: data.get("kind"),
        group: data.get("group"),
        instance: data.has("instance"),
      });
      if (isNew) parameters.push(seed);
      selectedName = name;
      collapsed.delete(seed.group);
      renderParameters();
    },
  );
}

function moveParameter(step) {
  const current = parameters.find(
    (parameter) => parameter.name === selectedName,
  );
  const siblings = parameters.filter(
    (parameter) => parameter.group === current?.group,
  );
  const sibling = siblings[siblings.indexOf(current) + step];
  if (!current || !sibling) return;
  const first = parameters.indexOf(current);
  const second = parameters.indexOf(sibling);
  [parameters[first], parameters[second]] = [
    parameters[second],
    parameters[first],
  ];
  renderParameters();
}

function closeShell(restore = false) {
  if (restore && lastApplied) ({ types, parameters, typeIndex } = lastApplied);
  app.replaceChildren();
  if (parent !== window) parent.postMessage("studio-close", "*");
}

app.addEventListener("click", (event) => {
  const control = event.target.closest("button[data-action]");
  if (!control) return;
  const { action, index, name, group } = control.dataset;
  switch (action) {
    case "close":
      closeShell(familyMode);
      break;
    case "project":
    case "favorites":
      switchLibrary(action);
      break;
    case "material-pick":
      material = materials[+index];
      if (libraryScope === "project") projectMaterial = material;
      renderMaterialList();
      renderSettings();
      message("");
      break;
    case "material-new": {
      let suffix = 1;
      while (materials.some((item) => item.name === `Material ${suffix}`))
        suffix++;
      material = makeMaterial([
        `Material ${suffix}`,
        "#c0bfc1",
        "None",
        "None",
        "None",
      ]);
      materials.push(material);
      projectMaterial = material;
      app.querySelector("#material-search").value = "";
      switchLibrary("project");
      app.querySelector("input[data-material=name]").select();
      break;
    }
    case "material-delete":
      if (material)
        promptFields(
          "Delete Material",
          `<p>Delete ${html(material.name)}?</p>`,
          () => {
            favoriteMaterials.delete(material);
            materials = materials.filter((item) => item !== material);
            material = currentMaterialList()[0];
            renderMaterialList();
            renderSettings();
          },
          "Delete",
        );
      break;
    case "material-save-favorite":
      favoriteMaterials.add(material);
      message(`Saved ${material.name} to Favorites.`);
      break;
    case "type-new":
      editType(true);
      break;
    case "type-rename":
      editType(false);
      break;
    case "type-delete":
      if (types.length === 1) {
        message("The last type cannot be deleted.");
      } else {
        types.splice(typeIndex, 1);
        typeIndex = Math.min(typeIndex, types.length - 1);
        renderTypeOptions();
      }
      break;
    case "parameter-group":
      if (!collapsed.delete(group)) collapsed.add(group);
      renderParameters();
      break;
    case "parameter-pick":
      selectedName = name;
      renderParameters();
      break;
    case "parameter-new":
      editParameter(true);
      break;
    case "parameter-edit":
      editParameter(false);
      break;
    case "parameter-delete":
      parameters = parameters.filter(
        (parameter) => parameter.name !== selectedName,
      );
      selectedName = "";
      renderParameters();
      break;
    case "parameter-up":
      moveParameter(-1);
      break;
    case "parameter-down":
      moveParameter(1);
      break;
    case "sort-up":
    case "sort-down":
      parameters.sort(
        (a, b) =>
          a.name.localeCompare(b.name) * (action === "sort-up" ? 1 : -1),
      );
      renderParameters();
      break;
    case "apply":
      lastApplied = snapshotFamily();
      message(`Changes applied to Type ${types[typeIndex].name}.`);
      break;
    case "cancel":
      closeShell(true);
      break;
    case "ok":
      closeShell();
      break;
  }
});

app.addEventListener("input", (event) => {
  const input = event.target;
  if (input.id === "material-search") renderMaterialList();
  if (input.id === "parameter-search") renderParameters();
  if (input.dataset.material === "transparency") {
    material.transparency = Number(input.value);
    document.querySelector("#transparency-value").textContent =
      `${input.value}%`;
    renderMaterialPreview();
  }
  if (input.dataset.material === "color") {
    material.color = input.value;
    document.querySelector("#color-hex").textContent =
      input.value.toUpperCase();
    renderMaterialList();
    renderMaterialPreview();
  }
});

app.addEventListener("change", (event) => {
  const input = event.target;
  const binding = input.dataset.material;
  if (binding) {
    if (
      binding === "name" &&
      (!input.value.trim() ||
        materials.some(
          (item) => item !== material && item.name === input.value.trim(),
        ))
    ) {
      message("Enter a unique material name.");
      input.value = material.name;
      return;
    }
    if (binding === "texture" && input.value === "Picture…") {
      const pick = document.createElement("input");
      pick.type = "file";
      pick.accept = "image/png,image/jpeg";
      pick.onchange = () => {
        if (!pick.files.length) return;
        material.texture = "Picture…";
        material.picture = URL.createObjectURL(pick.files[0]);
        renderSettings();
      };
      input.value = material.texture;
      pick.click();
      return;
    }
    if (binding !== "transparency" && binding !== "color")
      material[binding] = input.value.trim();
    if (binding === "name") renderMaterialList();
    if (["cut", "surface"].includes(binding)) {
      input.nextElementSibling.className = `pattern-chip ${patternClass(input.value)}`;
      renderMaterialPreview();
    }
    if (binding === "texture") renderSettings();
    return;
  }
  if (input.id === "type-select") {
    typeIndex = input.selectedIndex;
    message("");
    renderParameters();
  } else if (input.dataset.value) {
    const name = input.dataset.value;
    const parameter = parameters.find((row) => row.name === name);
    const value = input.type === "checkbox" ? input.checked : input.value;
    if (parameter.instance) parameter.value = value;
    else types[typeIndex].values[name] = value;
    for (const computed of app.querySelectorAll("[data-value][readonly]")) {
      computed.value = parameterValue(
        parameters.find((row) => row.name === computed.dataset.value),
      );
    }
    renderFamilyPreview();
  } else if (input.dataset.formula) {
    parameters.find((row) => row.name === input.dataset.formula).formula =
      input.value.trim();
    renderParameters();
  } else if (input.dataset.lock) {
    parameters.find((row) => row.name === input.dataset.lock).lock =
      input.checked;
  }
});

document.addEventListener("keydown", (event) => {
  if (event.key === "Escape" && !editDialog.open && app.querySelector(".shell"))
    closeShell(familyMode);
});
if (familyMode) openFamily();
else openMaterials();
