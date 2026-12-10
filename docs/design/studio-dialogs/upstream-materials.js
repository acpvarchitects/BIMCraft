/* Manage > Materials, Studio study of the pinned upstream three-column browser. */
function renderUpstreamMaterials(theme, brickTexture, closePreview) {
  const root = document.createElement("div");
  root.className = "studio-materials-current";
  root.dataset.theme = theme;
  const variants = [
    ["Brick", "#B25C46", "Brick", "Brick", "Brick", 900, 600],
    ["Ceramic tile", "#DEDCD2", "Solid Fill", "Square Grid", "Tile"],
    ["Concrete", "#BCBCB6", "Concrete", "None", "Concrete"],
    ["Concrete block", "#B0B0AA", "Crosshatch", "None", "Block"],
    ["Copper", "#B87333", "Solid Fill", "None", "Metal"],
    ["Fabric", "#B0A088", "None", "None", "Fabric"],
    ["Glass", "#A6C8E4", "None", "None", "None", 1000, 1000, 70],
    ["Gypsum board", "#F2F2EE", "None", "None", "None"],
    ["Insulation", "#E8D68C", "Insulation", "None", "Insulation"],
    ["Membrane", "#46464A", "Solid Fill", "None", "None"],
    ["Metal", "#96989E", "Solid Fill", "None", "Metal"],
    ["Plaster", "#EEEAE0", "None", "None", "Plaster"],
    ["Porcelain", "#F4F4F0", "None", "None", "None"],
    ["PVC", "#E2E2D6", "Solid Fill", "None", "None"],
    ["Roof tiles", "#AA5640", "Solid Fill", "Horizontal", "Roof Tiles"],
    ["Screed", "#CEC8BC", "Concrete", "None", "Concrete"],
    ["Timber", "#C49A66", "Diagonal", "Horizontal", "Boards"],
  ];
  const makeMaterial = (
    name,
    color = "#BCBCB6",
    cut = "None",
    surface = "None",
    texture = "None",
    width = 1000,
    height = 1000,
    transparency = 0,
  ) => ({
    name,
    color,
    cut,
    surface,
    texture,
    width,
    height,
    transparency,
    angle: 0,
    across: 0,
    up: 0,
    cutBack: "None",
    surfaceBack: "None",
    cutMode: "Pattern",
    surfaceMode: "Pattern",
    cutWidth: 1000,
    cutHeight: 1000,
    cutAngle: 0,
    cutAcross: 0,
    cutUp: 0,
    surfaceWidth: 1000,
    surfaceHeight: 1000,
    surfaceAngle: 0,
    surfaceAcross: 0,
    surfaceUp: 0,
    cutInk: color,
    surfaceInk: color,
    cutBackInk: color,
    surfaceBackInk: color,
    parameters: {},
    custom: {},
    favorite: false,
  });
  const materials = variants.map((entry) => makeMaterial(...entry));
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
  ];
  let current = materials[0];
  let favoritesOnly = false;
  let pickedImage;
  let angle = 0.66;
  let tilt = -0.49;
  const art = new Image();
  art.onload = () => drawCube();
  art.src = brickTexture;
  const marks = {
    search: '<circle cx="7" cy="7" r="4"/><path d="m10 10 3 3"/>',
    star: '<path d="m8 1.5 1.9 4 4.4.6-3.15 3.1.75 4.4L8 11.5l-3.9 2.1.75-4.4L1.7 6.1l4.4-.6z"/>',
    layers: '<path d="m8 2 6 3-6 3-6-3zm-6 6 6 3 6-3M2 11l6 3 6-3"/>',
    duplicate: '<path d="M6 6h8v8H6zM3 10H2V2h8v1"/>',
    trash:
      '<path d="M2.5 4.5h11m-8 0V2h5v2.5M4 4.5l.65 9h6.7l.65-9M7 7v4m2-4v4"/>',
    close: '<path d="m3.5 3.5 9 9m0-9-9 9"/>',
    plus: '<path d="M8 2.5v11m-5.5-5.5h11"/>',
    turn: '<path d="M3 6a5.3 5.3 0 1 1 1 6M3 6V2m0 4h4"/>',
  };
  const icon = (id) =>
    '<svg aria-hidden="true" viewBox="0 0 16 16">' + marks[id] + "</svg>";
  const safe = (value) =>
    String(value ?? "").replace(
      /[&<"']/g,
      (character) =>
        ({
          "&": "&amp;",
          "<": "&lt;",
          '"': "&quot;",
          "'": "&#39;",
        })[character],
    );
  const options = (values, selected) =>
    values
      .map(
        (value) =>
          "<option" +
          (value === selected ? " selected" : "") +
          ">" +
          safe(value) +
          "</option>",
      )
      .join("");
  const button = (action, label, glyph = "", classes = "") =>
    '<button type="button" data-command="' +
    action +
    '" class="' +
    classes +
    '" title="' +
    safe(label) +
    '" aria-label="' +
    safe(label) +
    '">' +
    (glyph ? icon(glyph) : "") +
    (classes.includes("icon-only") ? "" : safe(label)) +
    "</button>";

  root.innerHTML = `
  <style>
    .studio-materials-current{width:100%;height:100%;display:grid;place-items:center;color:var(--ink);font-size:13px}
    .studio-materials-current .window{width:min(1110px,calc(100% - 52px));height:min(724px,calc(100% - 64px));min-width:0;max-height:none}
    .studio-materials-current .bar h2{font-size:21px;line-height:28px;letter-spacing:-.3px}
    .studio-materials-current .inside{display:grid;grid-template-columns:222px minmax(0,1fr) 300px}
    .studio-materials-current .material-library,.studio-materials-current .material-inspect{min-height:0;background:var(--rail);display:flex;flex-direction:column}
    .studio-materials-current .material-library{border-right:1px solid var(--border)}
    .studio-materials-current .material-inspect{border-left:1px solid var(--border)}
    .studio-materials-current .library-tools,.studio-materials-current .preview-head{padding:13px 13px 10px}
    .studio-materials-current .list-head,.studio-materials-current .preview-head{display:flex;justify-content:space-between;align-items:center;gap:8px}
    .studio-materials-current h3{font-size:13px;line-height:18px;font-weight:620}
    .studio-materials-current .count,.studio-materials-current .hex{font:11px Mono,monospace;color:var(--muted);white-space:nowrap}
    .studio-materials-current .search-line{display:flex;gap:5px;align-items:center;margin:9px 0 6px}
    .studio-materials-current .search-field{display:flex;align-items:center;gap:6px;min-width:0;border:1px solid var(--border);background:var(--panel);border-radius:4px;height:29px;padding-left:7px;color:var(--muted)}
    .studio-materials-current .search-field input{background:none;border:0;width:100%;min-width:0;padding:4px;color:var(--ink);font-size:12px}
    .studio-materials-current .search-field input:focus{outline-offset:0}
    .studio-materials-current svg{width:15px;height:15px;fill:none;stroke:currentColor;stroke-width:1.35;stroke-linejoin:round;stroke-linecap:round;flex:none}
    .studio-materials-current button{display:inline-flex;align-items:center;justify-content:center;gap:5px;font-size:12px;min-height:27px;white-space:nowrap}
    .studio-materials-current .icon-only{width:28px;min-height:28px;padding:0}
    .studio-materials-current .titleglyph svg{width:16px;height:16px}
    .studio-materials-current [aria-pressed="true"]{color:var(--accent);border-color:var(--accent)}
    .studio-materials-current [aria-pressed="true"] svg{fill:color-mix(in srgb,var(--accent) 24%,transparent)}
    .studio-materials-current .library-buttons{display:flex;gap:5px;align-items:center}
    .studio-materials-current .library-buttons button:first-child{margin-right:auto}
    .studio-materials-current .list{min-height:0;flex:1;overflow:auto;scrollbar-width:thin;border-top:1px solid var(--border);padding:3px 0}
    .studio-materials-current .list-item{display:flex;align-items:center;gap:7px;min-height:28px;padding:0 8px;border-bottom:1px solid var(--faint,var(--border))}
    .studio-materials-current .list-item.selected{background:var(--tint,var(--panel));box-shadow:inset 2px 0 var(--accent)}
    .studio-materials-current .list-item:hover{background:var(--tint,var(--panel))}
    .studio-materials-current .list-item .select-row{height:27px;justify-content:flex-start;width:100%;border:0!important;background:transparent!important;padding:0;color:var(--ink);min-width:0}
    .studio-materials-current .list-item.selected .select-row{font-weight:620}
    .studio-materials-current .list-item .star{height:21px;min-height:0;flex:none;width:21px;padding:0;border:0!important;background:transparent!important;color:var(--muted)}
    .studio-materials-current .list-item .star[aria-pressed="true"]{color:var(--accent)}
    .studio-materials-current .list-item .star svg{width:12px;height:12px}
    .studio-materials-current .swatch{width:16px;height:16px;flex:none;border:1px solid var(--border);border-radius:3px;background-size:cover}
    .studio-materials-current .list-name{overflow:hidden;text-overflow:ellipsis}
    .studio-materials-current .editor{padding:13px 17px;overflow:auto;min-height:0;scrollbar-width:thin}
    .studio-materials-current .mat-section{margin:0 0 12px}
    .studio-materials-current .mat-section h3{margin-bottom:6px;display:flex;align-items:center;gap:8px}
    .studio-materials-current .mat-section h3:after{height:1px;background:var(--faint,var(--border));content:"";flex:1}
    .studio-materials-current .mat-field,.studio-materials-current .pattern-row{display:grid;align-items:center;grid-template-columns:136px minmax(0,1fr);gap:7px;min-height:30px}
    .studio-materials-current .mat-field>span,.studio-materials-current .pattern-row>span:first-child{color:var(--muted);line-height:1.24}
    .studio-materials-current input:not([type=color]):not([type=checkbox]),.studio-materials-current select{min-width:0;max-width:100%;color:var(--ink)}
    .studio-materials-current .mat-field input:not([type=color]):not([type=checkbox]),.studio-materials-current select{width:100%;border:1px solid var(--border);border-radius:4px;background:var(--panel);height:26px;padding:2px 6px;font-size:12px}
    .studio-materials-current input[type=number]{font-family:Mono,monospace}
    .studio-materials-current input[type=color]{width:31px;height:26px;background:var(--panel);border:1px solid var(--border);border-radius:4px;padding:2px 3px;cursor:pointer}
    .studio-materials-current .color-line,.studio-materials-current .texture-line{display:flex;align-items:center;gap:7px;min-width:0}
    .studio-materials-current .pattern-inputs{display:grid;gap:5px;grid-template-columns:minmax(0,1fr) auto 30px;align-items:center}
    .studio-materials-current .pattern-chip{height:24px;border-radius:3px;border:1px solid var(--border)}
    .studio-materials-current .pattern-chip.brick{background:
      repeating-linear-gradient(0deg,transparent 0 5px,var(--sample-ink) 5px 6px),
      linear-gradient(90deg,var(--sample-ink) 0 1px,transparent 1px 10px) 0 0 / 10px 6px repeat-x,
      linear-gradient(90deg,transparent 0 4px,var(--sample-ink) 4px 5px,transparent 5px 10px) 0 6px / 10px 6px repeat-x}
    .studio-materials-current .pattern-chip.solid-fill{background:var(--sample-ink)}
    .studio-materials-current .pattern-chip.diagonal{background:repeating-linear-gradient(135deg,transparent 0 4px,var(--sample-ink) 4px 5px)}
    .studio-materials-current .pattern-chip.horizontal{background:repeating-linear-gradient(0deg,transparent 0 4px,var(--sample-ink) 4px 5px)}
    .studio-materials-current .pattern-chip.vertical{background:repeating-linear-gradient(90deg,transparent 0 4px,var(--sample-ink) 4px 5px)}
    .studio-materials-current .pattern-chip.square-grid{background:repeating-linear-gradient(0deg,transparent 0 4px,var(--sample-ink) 4px 5px),repeating-linear-gradient(90deg,transparent 0 4px,var(--sample-ink) 4px 5px)}
    .studio-materials-current .pattern-chip.crosshatch{background:repeating-linear-gradient(45deg,transparent 0 4px,var(--sample-ink) 4px 5px),repeating-linear-gradient(135deg,transparent 0 4px,var(--sample-ink) 4px 5px)}
    .studio-materials-current .pattern-chip.concrete{background:radial-gradient(circle at 1px 3px,var(--sample-ink) 0 1px,transparent 1.2px) 0 0 / 5px 7px,radial-gradient(circle at 2px 1px,var(--sample-ink) 0 1px,transparent 1.2px) 2px 1px / 7px 4px}
    .studio-materials-current .pattern-chip.insulation{background:repeating-linear-gradient(65deg,transparent 0 5px,var(--sample-ink) 5px 6px) top / 100% 50% no-repeat,repeating-linear-gradient(115deg,transparent 0 5px,var(--sample-ink) 5px 6px) bottom / 100% 50% no-repeat}
    .studio-materials-current .fill-thumbnail{width:38px;height:38px;border:1px solid var(--border);border-radius:3px;object-fit:cover}
    .studio-materials-current .texture-grid{display:grid;grid-template-columns:1fr 1fr;gap:0 14px;margin-top:2px}
    .studio-materials-current .texture-grid .mat-field{grid-template-columns:minmax(100px,1fr) minmax(60px,85px)}
    .studio-materials-current .preview-head{padding-bottom:8px}
    .studio-materials-current .preview-head button{background:transparent!important}
    .studio-materials-current .preview-frame{margin:0 12px 10px;height:172px;border:1px solid var(--border);border-radius:5px;overflow:hidden;background:var(--panel);display:grid;place-items:center}
    .studio-materials-current .preview-frame canvas{width:100%;height:100%;min-height:0;touch-action:none;cursor:grab}
    .studio-materials-current .preview-frame canvas:active{cursor:grabbing}
    .studio-materials-current .parameter-scroll{min-height:0;overflow:auto;scrollbar-width:thin;padding:0 13px 11px}
    .studio-materials-current .parameter-scroll h3{margin:4px 0 7px}
    .studio-materials-current .parameter-scroll h4{font-size:11px;font-weight:610;margin:8px 0 3px;color:var(--muted)}
    .studio-materials-current .parameter-scroll .mat-field{grid-template-columns:96px minmax(0,1fr);min-height:27px}
    .studio-materials-current .parameter-scroll .mat-field input:not([type=checkbox]){height:23px}
    .studio-materials-current .parameter-scroll button{margin-top:4px}
    .studio-materials-current .library-editor{margin-top:7px}
    .studio-materials-current .library-editor input{border:1px solid var(--border);border-radius:4px;width:100%;height:26px;padding:3px 6px;background:var(--panel)}
    .studio-materials-current .library-editor .row{display:flex;gap:3px;margin-top:4px}
    .studio-materials-current .material-empty{padding:11px;color:var(--muted);font-size:12px}
    .studio-materials-current .foot .foot-status{margin-right:auto;color:var(--muted);font-size:12px}
    .studio-materials-current .foot [data-command=close]{background:var(--accent)!important;color:var(--on-accent,#fff)!important;border-color:var(--accent)!important;font-weight:600}
  </style>
  <section class="window" role="dialog" aria-modal="true" aria-label="Materials">
    <header class="bar"><span class="titleglyph">${icon("layers")}</span><h2>Materials</h2>${button("close", "Close Materials", "close", "icon-only cross")}</header>
    <div class="inside">
      <aside class="material-library" aria-label="Project materials">
        <div class="library-tools">
          <div class="list-head"><h3>Project materials</h3><span class="count"></span></div>
          <div class="search-line"><label class="search-field">${icon("search")}<input type="search" aria-label="Search materials" placeholder="Search materials"></label>${button("favorites", "Favorites only", "star", "icon-only")}</div>
          <div class="library-buttons">${button("new", "New", "plus")}${button("duplicate", "Duplicate", "duplicate", "icon-only")}${button("delete", "Delete", "trash", "icon-only")}</div>
          <div class="library-editor" hidden></div>
        </div>
        <div class="list" aria-label="Materials"></div>
      </aside>
      <div class="editor" aria-label="Appearance"></div>
      <aside class="material-inspect">
        <div class="preview-head"><h3>Preview</h3>${button("reset-view", "Reset preview orientation", "turn", "icon-only")}</div>
        <div class="preview-frame"><canvas width="540" height="340" tabindex="0" role="img" aria-label="Material cube. Drag or use arrow keys to turn."></canvas></div>
        <div class="parameter-scroll"></div>
      </aside>
    </div>
    <footer class="foot">${button("favorites", "Favorites…", "star")}<span class="foot-status" aria-live="polite"></span>${button("close", "Close")}</footer>
    <input type="file" class="material-file" accept="image/png,image/jpeg" hidden>
  </section>`;

  const $ = (selector) => root.querySelector(selector);
  const search = $(".search-field input");
  const list = $(".list");
  const editor = $(".editor");
  const params = $(".parameter-scroll");
  const canvas = $("canvas");
  const footStatus = $(".foot-status");
  const file = $(".material-file");
  function tileStyle(material) {
    const image =
      material.picture?.src ||
      (material.texture === "Brick" && art.complete ? art.src : "");
    return (
      "background-color:" +
      material.color +
      (image ? ";background-image:url('" + safe(image) + "')" : "")
    );
  }
  function renderList() {
    const query = search.value.toLowerCase().trim();
    const view = [...materials]
      .sort((a, b) => a.name.localeCompare(b.name))
      .filter(
        (item) =>
          (!favoritesOnly || item.favorite) &&
          item.name.toLowerCase().includes(query),
      );
    $(".count").textContent = view.length + " / " + materials.length;
    root
      .querySelectorAll('[data-command="favorites"]')
      .forEach((control) =>
        control.setAttribute("aria-pressed", favoritesOnly),
      );
    list.innerHTML = view.length
      ? view
          .map((item) => {
            const index = materials.indexOf(item);
            return (
              '<div class="list-item' +
              (item === current ? " selected" : "") +
              '"><button type="button" class="star" data-star="' +
              index +
              '" aria-pressed="' +
              item.favorite +
              '" aria-label="Favorite ' +
              safe(item.name) +
              '">' +
              icon("star") +
              "</button>" +
              '<button type="button" class="select-row" data-row="' +
              index +
              '" aria-pressed="' +
              (item === current) +
              '"><span class="swatch" style="' +
              tileStyle(item) +
              '"></span><span class="list-name">' +
              safe(item.name) +
              "</span></button></div>"
            );
          })
          .join("")
      : '<p class="material-empty">' +
        (favoritesOnly ? "No matching favorites" : "No matching materials") +
        "</p>";
  }
  const field = (name, inner) =>
    '<label class="mat-field"><span>' +
    safe(name) +
    "</span>" +
    inner +
    "</label>";
  const group = (title, body) =>
    '<section class="mat-section"><h3>' +
    safe(title) +
    "</h3>" +
    body +
    "</section>";
  const input = (key, type = "text", attributes = "") =>
    '<input data-field="' +
    key +
    '" type="' +
    type +
    '" value="' +
    safe(current[key]) +
    '" ' +
    attributes +
    ">";
  const choose = (key, values, label = "") =>
    '<select data-field="' +
    key +
    '" ' +
    (label ? 'aria-label="' + safe(label) + '"' : "") +
    ">" +
    options(values, current[key]) +
    "</select>";
  const color = (key, label = "") =>
    '<input data-field="' +
    key +
    '" type="color" value="' +
    current[key] +
    '" ' +
    (label ? 'aria-label="' + safe(label) + '"' : "") +
    ">";
  const number = (key, label, attributes = "") =>
    field(label, input(key, "number", 'step="any" ' + attributes));
  const materialSection = (key, title) => {
    const mode = key + "Mode";
    const keyBack = key + "Back";
    const row = (layer, pattern, ink) =>
      '<div class="pattern-row"><span>' +
      layer +
      '</span><div class="pattern-inputs">' +
      choose(pattern, patterns, title + " " + layer + " Pattern") +
      color(ink, title + " " + layer + " Color") +
      '<span aria-hidden="true" class="pattern-chip ' +
      current[pattern].toLowerCase().replaceAll(" ", "-") +
      '" style="--sample-ink:' +
      current[ink] +
      '"></span></div></div>';
    const fillImage = current[key + "Image"];
    const imageTools = fillImage
      ? field(
          "Image",
          '<span class="texture-line"><img alt="" class="fill-thumbnail" src="' +
            safe(fillImage.src) +
            '"><span>' +
            safe(fillImage.name) +
            "</span>" +
            button("image:" + key, "Replace Image…") +
            "</span>",
        ) +
        '<div class="texture-grid">' +
        number(key + "Width", "Image Width (mm)", 'min="1"') +
        number(key + "Height", "Image Height (mm)", 'min="1"') +
        number(key + "Angle", "Image Angle (°)") +
        number(key + "Across", "Image Offset Across (mm)") +
        number(key + "Up", "Image Offset Up (mm)") +
        "</div>"
      : "";
    const fills =
      current[mode] === "Pattern"
        ? row("Foreground", key, key + "Ink") +
          row("Background", keyBack, keyBack + "Ink")
        : imageTools;
    return group(
      title,
      field("Fill", choose(mode, ["Pattern", "Image"])) + fills,
    );
  };
  function renderEditor() {
    editor.innerHTML = current
      ? group("Identity", field("Name", input("name"))) +
        group(
          "Shading",
          field(
            "Color",
            '<span class="color-line">' +
              color("color") +
              '<span class="hex">' +
              current.color.toUpperCase() +
              "</span></span>",
          ) + number("transparency", "Transparency (%)", 'min="0" max="100"'),
        ) +
        materialSection("surface", "Surface Pattern") +
        materialSection("cut", "Cut Pattern") +
        group(
          "Texture",
          field(
            "Texture",
            '<span class="texture-line">' +
              choose(
                "texture",
                current.picture ? [...textures, "Picture"] : textures,
              ) +
              button("image:texture", "Load Image…") +
              "</span>",
          ) +
            (current.texture === "None"
              ? ""
              : '<div class="texture-grid">' +
                number("width", "Tile Width (mm)", 'min="1"') +
                number("height", "Tile Height (mm)", 'min="1"') +
                number("angle", "Texture Angle (°)") +
                number("across", "Offset Across (mm)") +
                number("up", "Offset Up (mm)") +
                "</div>"),
        )
      : '<p class="material-empty">Create a material to set its appearance.</p>';
  }
  function renderParameters() {
    if (!current) {
      params.innerHTML = "";
      return;
    }
    const fields = (keys) =>
      keys
        .map((key) =>
          field(
            key,
            '<input type="' +
              (key === "Cost" ? "number" : "text") +
              '" data-parameter="' +
              safe(key) +
              '" value="' +
              safe(current.parameters[key]) +
              '">',
          ),
        )
        .join("");
    params.innerHTML =
      "<h3>Parameters</h3><h4>Identity Data</h4>" +
      fields(["Mark", "Description", "Class", "Keywords", "Comments"]) +
      "<h4>Product Information</h4>" +
      fields(["Manufacturer", "Model", "Cost", "URL"]) +
      "<h4>Project Parameters</h4>" +
      fields(Object.keys(current.custom)) +
      button("add-parameter", "Add Parameter", "plus");
  }

  const mapTexture = document.createElement("canvas");
  mapTexture.width = mapTexture.height = 128;
  const swatch = mapTexture.getContext("2d");
  function textureFor(material) {
    if (material.picture && material.texture === "Picture")
      return material.picture;
    if (material.texture !== "Brick") return null;
    if (art.complete && art.naturalWidth) return art;
    swatch.fillStyle = "#d6b5a0";
    swatch.fillRect(0, 0, 128, 128);
    for (let row = 0; row < 12; row++) {
      for (let col = -1; col < 4; col++) {
        swatch.fillStyle = ["#a7513c", "#b25c46", "#ba6550", "#9e4b36"][
          (row * 3 + col + 4) % 4
        ];
        swatch.fillRect(col * 36 + (row % 2 ? 18 : 0), row * 11, 34, 9);
      }
    }
    return mapTexture;
  }

  function drawCube() {
    const ctx = canvas.getContext("2d");
    const { width, height } = canvas;
    ctx.clearRect(0, 0, width, height);
    if (!current) return;
    const texture = textureFor(current);
    const spin = ([x, y, z]) => {
      const cos = Math.cos(angle),
        sin = Math.sin(angle);
      const across = x * cos + z * sin,
        depth = -x * sin + z * cos;
      return [
        across,
        y * Math.cos(tilt) - depth * Math.sin(tilt),
        y * Math.sin(tilt) + depth * Math.cos(tilt),
      ];
    };
    const verts = [
      [-1, -1, -1],
      [1, -1, -1],
      [1, 1, -1],
      [-1, 1, -1],
      [-1, -1, 1],
      [1, -1, 1],
      [1, 1, 1],
      [-1, 1, 1],
    ];
    const points = verts.map((point) => {
      const [x, y] = spin(point);
      return [width / 2 + x * 100, height / 2 + y * 100 - 3];
    });
    const faces = [
      [
        [4, 5, 6, 7],
        [0, 0, 1],
      ],
      [
        [5, 1, 2, 6],
        [1, 0, 0],
      ],
      [
        [1, 0, 3, 2],
        [0, 0, -1],
      ],
      [
        [0, 4, 7, 3],
        [-1, 0, 0],
      ],
      [
        [0, 1, 5, 4],
        [0, -1, 0],
      ],
      [
        [7, 6, 2, 3],
        [0, 1, 0],
      ],
    ];
    ctx.save();
    ctx.fillStyle = theme === "dark" ? "rgba(0,0,0,.28)" : "rgba(54,34,28,.10)";
    ctx.beginPath();
    ctx.ellipse(width / 2, height * 0.89, 112, 15, 0, 0, Math.PI * 2);
    ctx.fill();
    ctx.restore();
    const opacity = Math.max(0.16, 1 - current.transparency / 100);
    faces
      .filter(([, normal]) => spin(normal)[2] > 0.005)
      .forEach(([indices, normal]) => {
        const [a, b, d, c] = indices.map((index) => points[index]);
        ctx.save();
        ctx.globalAlpha = opacity;
        ctx.beginPath();
        ctx.moveTo(...a);
        [b, d, c].forEach((point) => ctx.lineTo(...point));
        ctx.closePath();
        ctx.clip();
        ctx.fillStyle = current.color;
        ctx.fillRect(0, 0, width, height);
        if (texture) {
          ctx.save();
          ctx.transform(
            b[0] - a[0],
            b[1] - a[1],
            c[0] - a[0],
            c[1] - a[1],
            a[0],
            a[1],
          );
          ctx.translate(0.5, 0.5);
          ctx.rotate((current.angle * Math.PI) / 180);
          const repeatX = Math.max(0.3, Math.min(6, 900 / current.width));
          const repeatY = Math.max(0.3, Math.min(6, 600 / current.height));
          const tile = ctx.createPattern(texture, "repeat");
          if (tile) {
            const texW = texture.naturalWidth || texture.width,
              texH = texture.naturalHeight || texture.height;
            tile.setTransform(
              new DOMMatrix()
                .translate(current.across / 900, current.up / 600)
                .scale(1 / (texW * repeatX), 1 / (texH * repeatY)),
            );
            ctx.fillStyle = tile;
            ctx.fillRect(-2, -2, 4, 4);
          }
          ctx.restore();
        }
        const light = spin(normal);
        const diff = light[0] * -0.38 + light[1] * -0.72 + light[2] * 0.29;
        ctx.fillStyle =
          diff > 0
            ? "rgba(255,255,255," + diff * 0.19 + ")"
            : "rgba(0,0,0," + (-diff * 0.42 + 0.07) + ")";
        ctx.fillRect(0, 0, width, height);
        ctx.restore();
        ctx.save();
        ctx.lineWidth = 1.5;
        ctx.strokeStyle = theme === "dark" ? "#171413" : "#745b53";
        ctx.globalAlpha = opacity;
        ctx.stroke();
        ctx.restore();
      });
  }

  function renderData() {
    renderList();
    renderEditor();
    renderParameters();
    drawCube();
    root
      .querySelectorAll('[data-command="duplicate"],[data-command="delete"]')
      .forEach((control) => {
        control.disabled = !current;
      });
  }
  function closeInline() {
    const inline = $(".library-editor");
    inline.hidden = true;
    inline.replaceChildren();
  }
  function editLibrary(operation) {
    const inline = $(".library-editor");
    const duplicate = operation === "duplicate";
    const remove = operation === "delete";
    inline.hidden = false;
    inline.innerHTML = remove
      ? "<p>Delete " +
        safe(current.name) +
        '?</p><div class="row">' +
        button("accept-library", "Delete") +
        button("dismiss-library", "Cancel") +
        "</div>"
      : '<label><span>Name</span><input aria-label="Material name" value="' +
        safe(
          duplicate
            ? current.name + " 2"
            : "Material " + (materials.length + 1),
        ) +
        '"></label><div class="row">' +
        button("accept-library", duplicate ? "Duplicate" : "Create") +
        button("dismiss-library", "Cancel") +
        "</div>";
    inline.dataset.operation = operation;
    inline.querySelector("input")?.select();
  }
  function acceptLibrary() {
    const inline = $(".library-editor");
    const operation = inline.dataset.operation;
    if (operation === "delete") {
      materials.splice(materials.indexOf(current), 1);
      current = materials[0];
    } else {
      const name = inline.querySelector("input").value.trim();
      if (!name || materials.some((material) => material.name === name)) {
        footStatus.textContent = "Choose a unique material name.";
        return;
      }
      current =
        operation === "duplicate"
          ? {
              ...current,
              name,
              favorite: false,
              parameters: { ...current.parameters },
              custom: { ...current.custom },
            }
          : makeMaterial(name);
      materials.push(current);
      search.value = "";
      favoritesOnly = false;
    }
    closeInline();
    renderData();
    footStatus.textContent = "";
  }

  let pointer;
  canvas.addEventListener("pointerdown", (event) => {
    pointer = event.pointerId;
    canvas.setPointerCapture(pointer);
  });
  canvas.addEventListener("pointermove", (event) => {
    if (pointer !== event.pointerId) return;
    angle += event.movementX * 0.018;
    tilt = Math.max(-1.4, Math.min(1.4, tilt + event.movementY * 0.018));
    drawCube();
  });
  canvas.addEventListener("lostpointercapture", () => {
    pointer = undefined;
  });
  canvas.addEventListener("keydown", (event) => {
    if (
      !["ArrowLeft", "ArrowRight", "ArrowUp", "ArrowDown"].includes(event.key)
    )
      return;
    event.preventDefault();
    if (event.key === "ArrowLeft" || event.key === "ArrowRight")
      angle += event.key === "ArrowLeft" ? -0.12 : 0.12;
    else
      tilt = Math.max(
        -1.4,
        Math.min(1.4, tilt + (event.key === "ArrowUp" ? -0.12 : 0.12)),
      );
    drawCube();
  });

  root.addEventListener("click", (event) => {
    const row = event.target.closest("[data-row]");
    const star = event.target.closest("[data-star]");
    const command = event.target.closest("[data-command]")?.dataset.command;
    if (row) {
      current = materials[Number(row.dataset.row)];
      closeInline();
      renderData();
    } else if (star) {
      const material = materials[Number(star.dataset.star)];
      material.favorite = !material.favorite;
      renderList();
    } else if (command === "favorites") {
      favoritesOnly = !favoritesOnly;
      renderList();
    } else if (["new", "duplicate", "delete"].includes(command)) {
      editLibrary(command);
    } else if (command === "accept-library") {
      acceptLibrary();
    } else if (command === "dismiss-library") {
      closeInline();
    } else if (command === "reset-view") {
      angle = 0.66;
      tilt = -0.49;
      drawCube();
    } else if (command?.startsWith("image:")) {
      pickedImage = command.split(":")[1];
      file.click();
    } else if (command === "add-parameter") {
      if (params.querySelector(".new-parameter")) return;
      const panel = document.createElement("div");
      panel.className = "new-parameter";
      panel.innerHTML =
        field("Parameter Name", '<input type="text">') +
        button("save-parameter", "Create", "plus");
      params.append(panel);
      panel.querySelector("input").focus();
    } else if (command === "save-parameter") {
      const name = params.querySelector(".new-parameter input").value.trim();
      if (!name || name in current.custom) return;
      current.custom[name] = "Text";
      renderParameters();
    } else if (command === "close") {
      closePreview();
    }
  });
  search.addEventListener("input", renderList);
  file.addEventListener("change", () => {
    const image = file.files[0];
    file.value = "";
    if (!image || !pickedImage || !current) return;
    if (pickedImage === "texture") {
      const chosen = current;
      const picture = new Image();
      const blobUrl = URL.createObjectURL(image);
      picture.onload = () => {
        chosen.picture = picture;
        chosen.texture = "Picture";
        renderData();
      };
      picture.src = blobUrl;
    } else {
      const key = pickedImage;
      const chosen = current;
      const imageURL = URL.createObjectURL(image);
      const picture = new Image();
      picture.onload = () => {
        chosen[key + "Image"] = { src: imageURL, name: image.name };
        chosen[key + "Mode"] = "Image";
        renderEditor();
      };
      picture.src = imageURL;
    }
  });
  root.addEventListener("change", (event) => {
    const control = event.target;
    const key = control.dataset.field;
    const param = control.dataset.parameter;
    if (!current) return;
    if (param) {
      current.parameters[param] = control.value.trim();
      return;
    }
    if (!key) return;
    const value =
      control.type === "number" ? control.valueAsNumber : control.value.trim();
    if (
      (key === "name" &&
        (!value ||
          materials.some(
            (material) => material !== current && material.name === value,
          ))) ||
      (control.type === "number" &&
        (!Number.isFinite(value) || !control.checkValidity()))
    ) {
      control.value = current[key];
      footStatus.textContent =
        key === "name"
          ? "Choose a unique material name."
          : "Enter a value in the field’s range.";
      return;
    }
    if (key.endsWith("Mode") && value === "Image") {
      pickedImage = key.slice(0, -4);
      control.value = current[key];
      file.click();
      return;
    }
    current[key] = value;
    footStatus.textContent = "";
    if (
      key.endsWith("Mode") ||
      key === "texture" ||
      key.endsWith("Ink") ||
      key === "color" ||
      key.startsWith("surface") ||
      key.startsWith("cut")
    )
      renderEditor();
    renderList();
    drawCube();
  });
  renderData();
  return root;
}
window.renderUpstreamMaterials = renderUpstreamMaterials;
