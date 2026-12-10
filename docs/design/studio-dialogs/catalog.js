const designs = [
  {
    id: "settings",
    sourceId: "settings",
    title: "Settings",
    context: "File · User preferences",
    group: "Project settings",
    source: "settings.rs:503",
    layout: "navigator",
    summary:
      "Keep the page rail fixed as preferences change. Give Profile, Presets and Theme distinct sections so choosing Light in the Rev profile requires one stop.",
    pages: [
      {
        name: "User Interface",
        sections: [
          {
            title: "Profile",
            fields: [["Profile", "Rev", "select", "BIMCraft|Rev"]],
          },
          {
            title: "Presets",
            fields: [
              ["Project scale", "Team", "select", "Sketch|Studio|Team"],
              ["Preset name", "", "text"],
            ],
          },
          {
            title: "Save a preset",
            columns: ["Preset name", "Project scale"],
            rows: [],
            tools: ["Save Preset"],
            selectable: false,
          },
          {
            title: "Theme",
            fields: [
              [
                "Theme",
                "Light",
                "select",
                "As the System|Light|Dark|Dark UI, Light Canvas|Dracula|Midnight|AMOLED",
              ],
              ["Accent colour", "#842513", "color"],
              ["Panel colour", "#F9F9F9", "color"],
              ["Canvas colour", "#FFFFFF", "color"],
              ["Text colour", "#24201E", "color"],
            ],
          },
          {
            title: "Layout and language",
            fields: [
              ["Layout", "Floating", "select", "Floating|Compact"],
              [
                "Language",
                "English",
                "select",
                "English|Português|Español|Polski|Čeština|Français|Deutsch|Nederlands|Italiano|Tiếng Việt|Chinese (Simplified)|Chinese (Traditional)",
              ],
              ["Minimize the ribbon to its tabs", false, "check"],
              ["Use the system's title bar", false, "check"],
            ],
          },
          {
            title: "Palettes and keyboard",
            fields: [
              ["Properties", true, "check"],
              ["Project Browser", true, "check"],
              ["Shortcuts need Ctrl", false, "check"],
              ["Show the view's name in the corner of plans", true, "check"],
            ],
          },
          {
            title: "Palettes",
            columns: ["Palette", "Visible"],
            rows: [],
            tools: ["Reset Palette Layout"],
            selectable: false,
          },
        ],
      },
      {
        name: "Performance",
        sections: [
          {
            title: "Graphics card",
            fields: [
              ["Draw the 3D view on the graphics card", false, "check"],
              ["Renderer", "Processor", "read"],
            ],
          },
          {
            title: "3D view",
            fields: [["Fill what the section box cuts", true, "check"]],
          },
          {
            title: "Coming in a later version",
            fields: [
              ["Undo steps kept", "100", "read"],
              ["3D view resolution", "Full", "read"],
              ["Smooth lines (anti-aliasing)", "On", "read"],
              ["Redraw views in the background", "Off", "read"],
            ],
          },
        ],
      },
      {
        name: "Graphics",
        sections: [
          {
            title: "Point clouds",
            fields: [["High contrast colour", "#FFB4A5", "color"]],
          },
          {
            title: "Point clouds",
            columns: ["Setting"],
            rows: [],
            tools: ["Reset Colour"],
            selectable: false,
          },
          {
            title: "Coming in a later version",
            fields: [
              ["Selection colour", "Follows accent", "read"],
              ["Highlight what's under the cursor", "On", "read"],
              ["Background of the 3D view", "Plain", "read"],
            ],
          },
        ],
      },
      {
        name: "Files",
        sections: [
          {
            title: "Saving",
            fields: [["Compressed save", false, "check"]],
          },
          {
            title: "Autosave",
            fields: [
              ["Autosave in the background", true, "check"],
              ["Save a recovery copy every (min)", "2", "number"],
            ],
          },
          {
            title: "Recovery copies",
            text: "Recovery copies are kept beside saved projects. Untitled projects use the temporary folder.",
          },
        ],
      },
      {
        name: "Templates",
        sections: [
          {
            title: "Project templates",
            columns: ["Name", "File"],
            rows: [["Office template", "office.bimtemplate"]],
            tools: ["Add…", "Remove"],
            selectable: true,
          },
        ],
      },
      {
        name: "Agents",
        sections: [
          {
            title: "Control port",
            fields: [
              ["Let agents work on this project", false, "check"],
              ["Port", "0", "number"],
              ["Status", "Off: no agent can reach this window", "read"],
            ],
          },
          {
            title: "Editing",
            fields: [["Allow agents to edit this project", false, "check"]],
          },
        ],
      },
      {
        name: "Assistant",
        sections: [
          {
            title: "Provider and model",
            fields: [
              [
                "Provider",
                "OpenAI",
                "select",
                "Anthropic Claude|OpenAI|Google Gemini",
              ],
              ["Model", "", "text"],
              ["API key", "Not configured", "read"],
            ],
          },
          {
            title: "Tokens used",
            fields: [
              ["Project", "0", "read"],
              ["Total", "0", "read"],
            ],
          },
          {
            title: "Saved chats",
            columns: ["Scope"],
            rows: [],
            tools: ["Delete the saved chats"],
            selectable: false,
          },
        ],
      },
      {
        name: "Co-Work",
        sections: [
          {
            title: "Session defaults",
            fields: [
              ["Your name", "Sample editor", "text"],
              ["Listen on", "127.0.0.1", "text"],
              ["Port", "47624", "number"],
              ["Visible on this network", false, "check"],
            ],
          },
        ],
      },
      {
        name: "Updates",
        sections: [
          {
            title: "Update availability",
            text: "This copy doesn’t look for updates.",
          },
        ],
      },
    ],
    actions: ["Close"],
    native: "settings-rev-profile",
    sourceLabel: "settings.rs:503",
    url: "https://github.com/acpvarchitects/BIMCraft/blob/43d993d48737bea4ae95c88ba87caec9ffdd2ff5/crates/ui-egui/src/settings.rs#L503",
    revisionLabel: "Family Editor fork · 43d993d48",
  },
  {
    id: "settings-upstream",
    sourceId: "settings",
    title: "Settings",
    context: "Pinned upstream · Fresh BIMCraft profile",
    group: "Project settings",
    source: "settings.rs:517",
    layout: "navigator",
    summary:
      "Keep the active profile and Project scale visible before changing appearance. Put frame-rate limits on Performance beside the active renderer, while a fixed section rail keeps every settings page reachable.",
    pages: [
      {
        name: "User Interface",
        sections: [
          {
            title: "Profile",
            fields: [["Profile", "BIMCraft", "select", "BIMCraft|Rev"]],
          },
          {
            title: "Presets",
            fields: [
              ["Project scale", "Team", "select", "Sketch|Studio|Team"],
              ["Preset name", "", "text"],
            ],
          },
          {
            title: "Save a preset",
            columns: ["Preset name", "Project scale"],
            rows: [],
            tools: ["Save Preset"],
            selectable: false,
          },
          {
            title: "Preset contents",
            text: "A preset keeps its own palettes, panels, tools, scale and profile. Use Edit Tools to arrange the selected preset.",
          },
          {
            title: "Theme",
            fields: [
              [
                "Theme",
                "As the System",
                "select",
                "As the System|Light|Dark|Dark UI, Light Canvas|Dracula|Midnight|AMOLED",
              ],
              ["Accent colour", "#2678DA", "color"],
              ["Panel colour", "#FAFBFC", "color"],
              ["Canvas colour", "#FFFFFF", "color"],
              ["Text colour", "#262A32", "color"],
            ],
          },
          {
            title: "Layout and language",
            fields: [
              ["Layout", "Floating", "select", "Floating|Compact"],
              [
                "Language",
                "English",
                "select",
                "English|Português|Español|Polski|Čeština|Français|Deutsch|Nederlands|Italiano|Tiếng Việt|Chinese (Simplified)|Chinese (Traditional)",
              ],
              ["Minimize the ribbon to its tabs", false, "check"],
              ["Use the system's title bar", false, "check"],
            ],
          },
          {
            title: "Palettes and keyboard",
            fields: [
              ["Tools", true, "check"],
              ["Inspector", true, "check"],
              ["Navigator", true, "check"],
              ["Shortcuts need Ctrl", false, "check"],
              ["Show the view's name in the corner of plans", true, "check"],
            ],
          },
          {
            title: "Palettes",
            columns: ["Palette", "Visible"],
            rows: [],
            tools: ["Reset Palette Layout"],
            selectable: false,
          },
        ],
      },
      {
        name: "Performance",
        sections: [
          {
            title: "Graphics card",
            fields: [
              [
                "Draw the 3D view on the graphics card",
                "Unavailable on this processor-only capture",
                "read",
              ],
              ["Renderer", "Processor", "read"],
            ],
          },
          {
            title: "Frame rate",
            fields: [
              [
                "Frame rate limit",
                "Automatic",
                "select",
                "Automatic|60 frames a second|30 frames a second|15 frames a second|10 frames a second",
              ],
            ],
          },
          {
            title: "3D view",
            fields: [["Fill what the section box cuts", true, "check"]],
          },
          {
            title: "Coming in a later version",
            fields: [
              ["Undo steps kept", "100", "read"],
              ["3D view resolution", "Full", "read"],
              ["Smooth lines (anti-aliasing)", "On", "read"],
              ["Redraw views in the background", "Off", "read"],
            ],
          },
        ],
      },
      {
        name: "Graphics",
        sections: [
          {
            title: "Point clouds",
            fields: [["High contrast colour", "#DC143C", "color"]],
          },
          {
            title: "Point clouds",
            columns: ["Setting"],
            rows: [],
            tools: ["Reset Colour"],
            selectable: false,
          },
          {
            title: "Coming in a later version",
            fields: [
              ["Selection colour", "Follows accent", "read"],
              ["Highlight what's under the cursor", "On", "read"],
              ["Background of the 3D view", "Plain", "read"],
            ],
          },
        ],
      },
      {
        name: "Files",
        sections: [
          {
            title: "Saving",
            fields: [["Compressed save", false, "check"]],
          },
          {
            title: "Autosave",
            fields: [
              ["Autosave in the background", true, "check"],
              ["Save a recovery copy every (min)", "2", "number"],
            ],
          },
          {
            title: "Recovery copies",
            text: "Recovery copies are kept beside saved projects. Untitled projects use the temporary folder.",
          },
        ],
      },
      {
        name: "Templates",
        sections: [
          {
            title: "Project templates",
            columns: ["Name", "File"],
            rows: [],
            tools: ["Add…", "Remove"],
            selectable: true,
          },
        ],
      },
      {
        name: "Agents",
        sections: [
          {
            title: "Control port",
            fields: [
              ["Let agents work on this project", false, "check"],
              ["Port", "0", "number"],
              ["Status", "Off: no agent can reach this window", "read"],
            ],
          },
          {
            title: "Editing",
            fields: [["Allow agents to edit this project", false, "check"]],
          },
        ],
      },
      {
        name: "Assistant",
        sections: [
          {
            title: "Provider and model",
            fields: [
              [
                "Provider",
                "Anthropic Claude",
                "select",
                "Anthropic Claude|OpenAI|Google Gemini",
              ],
              ["Model", "claude-sonnet-5-5", "text"],
              ["API key", "Not configured", "read"],
            ],
          },
          {
            title: "Tokens used",
            fields: [
              ["Project", "0", "read"],
              ["Total", "0", "read"],
            ],
          },
          {
            title: "Saved chats",
            columns: ["Scope"],
            rows: [],
            tools: ["Delete the saved chats"],
            selectable: false,
          },
        ],
      },
      {
        name: "Co-Work",
        sections: [
          {
            title: "Session defaults",
            fields: [
              ["Your name", "Sample editor", "text"],
              ["Listen on", "127.0.0.1", "text"],
              ["Port", "47624", "number"],
              ["Visible on this network", false, "check"],
            ],
          },
        ],
      },
      {
        name: "Updates",
        sections: [
          {
            title: "Update availability",
            text: "This copy doesn’t look for updates.",
          },
        ],
      },
    ],
    actions: ["Close"],
    revision: "upstream",
    variants: [
      "The fresh native capture opens in the BIMCraft profile, with Team scale and As the System on a light desktop.",
      "Rev switches to the discipline ribbon and uses Properties and Project Browser for the corresponding palettes.",
      "A saved preset keeps its own palettes, panels, tools, scale and profile. Edit Tools records the layout in that preset.",
    ],
    native: "settings",
    sourceLabel: "settings.rs:517",
    url: "https://github.com/IPedrax/BIMCraft/blob/f902289cc037272254b51b834d9f81f97192520b/crates/ui-egui/src/settings.rs#L517",
    revisionLabel: "Upstream main · f902289cc",
  },
  {
    id: "project-information",
    sourceId: "project-information",
    title: "Project Information",
    context: "Manage · Sample House",
    group: "Project settings",
    source: "projectinfo.rs:111",
    layout: "form",
    summary:
      "Separate project identity, issue details and organization into short sections. Keep the captured Sample House name and empty fields so edits are easy to compare.",
    pages: [
      {
        name: "Overview",
        sections: [
          {
            title: "Identity Data",
            fields: [
              ["Project Name", "Sample House", "text"],
              ["Project Number", "", "text"],
              ["Client Name", "", "text"],
              ["Project Address", "", "area"],
              ["Building Name", "", "text"],
            ],
          },
          {
            title: "Issue details",
            fields: [
              ["Project Status", "", "text"],
              ["Project Issue Date", "", "text"],
            ],
          },
          {
            title: "Organization",
            fields: [
              ["Author", "", "text"],
              ["Organization Name", "", "text"],
              ["Organization Description", "", "text"],
            ],
          },
        ],
      },
    ],
    actions: ["OK", "Cancel"],
    variants: [
      "Project Parameters appear below Identity Data when bound to Project Information. Yes/No uses a checkbox and read-only bindings remain visible.",
    ],
    native: "project-information",
    sourceLabel: "projectinfo.rs:111",
    url: "https://github.com/acpvarchitects/BIMCraft/blob/43d993d48737bea4ae95c88ba87caec9ffdd2ff5/crates/ui-egui/src/projectinfo.rs#L111",
    revisionLabel: "Family Editor fork · 43d993d48",
  },
  {
    id: "object-styles",
    sourceId: "object-styles",
    title: "Object Styles",
    context: "Manage · Category pens",
    group: "Graphics and annotation",
    source: "objectstyles.rs:63",
    layout: "table",
    summary:
      "Compare projection and cut pens side by side. Keep the selected category’s two editable pens together and give Reset its own place in the footer.",
    pages: [
      {
        name: "Overview",
        sections: [
          {
            title: "Category pen assignments",
            columns: ["Category", "Projection", "Cut"],
            rows: [
              ["Air Terminals", "4 · 0.18 mm", "10 · 0.35 mm"],
              ["Beams", "4 · 0.18 mm", "10 · 0.35 mm"],
              ["Cable Trays", "4 · 0.18 mm", "10 · 0.35 mm"],
              ["Cables", "4 · 0.18 mm", "10 · 0.35 mm"],
              ["Casework", "4 · 0.18 mm", "10 · 0.35 mm"],
              ["Ceilings", "4 · 0.18 mm", "10 · 0.35 mm"],
              ["Columns", "4 · 0.18 mm", "10 · 0.35 mm"],
              ["Conduits", "4 · 0.18 mm", "10 · 0.35 mm"],
              ["Data Outlets", "4 · 0.18 mm", "10 · 0.35 mm"],
              ["Doors", "4 · 0.18 mm", "6 · 0.22 mm"],
              ["Doors › Opening", "4 · 0.18 mm", "6 · 0.22 mm"],
              ["Down Conductors", "4 · 0.18 mm", "10 · 0.35 mm"],
              ["Drains", "4 · 0.18 mm", "10 · 0.35 mm"],
              ["Ducts", "4 · 0.18 mm", "10 · 0.35 mm"],
              ["Earthing Conductors", "4 · 0.18 mm", "10 · 0.35 mm"],
              ["Earthing Electrodes", "4 · 0.18 mm", "10 · 0.35 mm"],
              ["Electrical Equipment", "4 · 0.18 mm", "10 · 0.35 mm"],
              ["Floors", "4 · 0.18 mm", "10 · 0.35 mm"],
              ["Roofs", "4 · 0.18 mm", "10 · 0.35 mm"],
              ["Walls", "4 · 0.18 mm", "10 · 0.35 mm"],
              ["Windows", "4 · 0.18 mm", "6 · 0.22 mm"],
            ],
            tools: [],
            selectable: true,
          },
          {
            title: "Selected category · Air Terminals",
            fields: [
              [
                "Projection",
                "4 · 0.18 mm",
                "select",
                "Hairline|1 · 0.10 mm|2 · 0.13 mm|3 · 0.15 mm|4 · 0.18 mm|5 · 0.20 mm|6 · 0.22 mm|7 · 0.25 mm|8 · 0.28 mm|9 · 0.30 mm|10 · 0.35 mm|11 · 0.40 mm|12 · 0.50 mm|13 · 0.70 mm|14 · 1.00 mm|15 · 1.40 mm|16 · 2.00 mm",
              ],
              [
                "Cut",
                "10 · 0.35 mm",
                "select",
                "Hairline|1 · 0.10 mm|2 · 0.13 mm|3 · 0.15 mm|4 · 0.18 mm|5 · 0.20 mm|6 · 0.22 mm|7 · 0.25 mm|8 · 0.28 mm|9 · 0.30 mm|10 · 0.35 mm|11 · 0.40 mm|12 · 0.50 mm|13 · 0.70 mm|14 · 1.00 mm|15 · 1.40 mm|16 · 2.00 mm",
              ],
            ],
          },
          {
            title: "Scope",
            text: "Category pens apply to plans and sections. Visibility/Graphics overrides are specific to a view.",
          },
        ],
      },
    ],
    actions: ["Reset", "OK", "Cancel", "Apply"],
    variants: [
      "Family Editor places the current family’s category and subcategories first. Category pens are project settings.",
    ],
    native: "object-styles",
    sourceLabel: "objectstyles.rs:63",
    url: "https://github.com/acpvarchitects/BIMCraft/blob/43d993d48737bea4ae95c88ba87caec9ffdd2ff5/crates/ui-egui/src/objectstyles.rs#L63",
    revisionLabel: "Family Editor fork · 43d993d48",
  },
  {
    id: "technical-standards",
    sourceId: "technical-standards-dialog",
    title: "Technical Standards",
    context: "Manage · ISO (International)",
    group: "Project settings",
    source: "standards.rs:271",
    layout: "navigator",
    summary:
      "Anchor the preset and adaptation choices across the reference pages. Align the ISO values and units, and keep Reset to NBR Defaults separate from applying a preset.",
    pages: [
      {
        name: "Overview",
        sections: [
          {
            title: "Drawing standard",
            fields: [
              [
                "Standard Preset",
                "ISO (International)",
                "select",
                "NBR (Brasil — ABNT)|ISO (International)|ANSI / AIA (United States)|EN / Eurocodes (European Union)|JIS (Japan)",
              ],
            ],
          },
          {
            title: "International Organization for Standardization (ISO)",
            fields: [
              ["Region / Country", "International / Global", "read"],
              [
                "Governing Body",
                "ISO — International Organization for Standardization",
                "read",
              ],
              ["Projection Method", "1st Angle", "read"],
              ["Suggested Units", "Millimetres", "read"],
              ["Default Sheet Size", "A3", "read"],
            ],
          },
          {
            title: "Standards Included in this Preset",
            items: [
              "ISO 128 · General principles of representation",
              "ISO 5457 · Sizes and layout of drawing sheets",
              "ISO 129-1 · Presentation of dimensions and tolerances",
              "ISO 7200 · Data fields in title blocks",
            ],
          },
          {
            title: "Apply to project",
            fields: [
              ["Adapt Line Weights", true, "check"],
              ["Adapt Object Styles", true, "check"],
              ["Adapt Project Units", true, "check"],
            ],
          },
        ],
      },
      {
        name: "Line Weights",
        sections: [
          {
            title: "Drawing standard",
            fields: [
              [
                "Standard Preset",
                "ISO (International)",
                "select",
                "NBR (Brasil — ABNT)|ISO (International)|ANSI / AIA (United States)|EN / Eurocodes (European Union)|JIS (Japan)",
              ],
            ],
          },
          {
            title: "ISO 128 line series",
            columns: ["Application", "Width"],
            rows: [
              ["Main elements in cut", "0.50 mm"],
              ["Projected outlines", "0.25 / 0.35 mm"],
              ["Annotation and hatching", "0.18 mm"],
            ],
            tools: [],
            selectable: false,
          },
          {
            title: "Line width series",
            items: ["0.18 · 0.25 · 0.35 · 0.50 · 0.70 · 1.00 mm"],
          },
          {
            title: "Annotation Pens (mm on paper)",
            columns: ["Pen", "Width (mm)"],
            rows: [
              ["1", "0.10 mm"],
              ["2", "0.13 mm"],
              ["3", "0.15 mm"],
              ["4", "0.18 mm"],
              ["5", "0.20 mm"],
              ["6", "0.22 mm"],
              ["7", "0.25 mm"],
              ["8", "0.28 mm"],
              ["9", "0.30 mm"],
              ["10", "0.35 mm"],
              ["11", "0.40 mm"],
              ["12", "0.50 mm"],
              ["13", "0.70 mm"],
              ["14", "1.00 mm"],
              ["15", "1.40 mm"],
              ["16", "2.00 mm"],
            ],
            tools: [],
            selectable: false,
          },
          {
            title: "Apply to project",
            fields: [
              ["Adapt Line Weights", true, "check"],
              ["Adapt Object Styles", true, "check"],
              ["Adapt Project Units", true, "check"],
            ],
          },
        ],
      },
      {
        name: "Sheets & Margins",
        sections: [
          {
            title: "Drawing standard",
            fields: [
              [
                "Standard Preset",
                "ISO (International)",
                "select",
                "NBR (Brasil — ABNT)|ISO (International)|ANSI / AIA (United States)|EN / Eurocodes (European Union)|JIS (Japan)",
              ],
            ],
          },
          {
            title: "Sheet conventions",
            fields: [
              ["Left Filing / Binding Margin", "20.0 mm", "read"],
              ["Other Borders (Top, Right, Bottom)", "10.0 mm", "read"],
              ["Title Block Width", "180 mm", "read"],
              ["Folding Marks", "Inactive (flat storage)", "read"],
            ],
          },
          {
            title: "Apply to project",
            fields: [
              ["Adapt Line Weights", true, "check"],
              ["Adapt Object Styles", true, "check"],
              ["Adapt Project Units", true, "check"],
            ],
          },
        ],
      },
      {
        name: "Object Styles",
        sections: [
          {
            title: "Drawing standard",
            fields: [
              [
                "Standard Preset",
                "ISO (International)",
                "select",
                "NBR (Brasil — ABNT)|ISO (International)|ANSI / AIA (United States)|EN / Eurocodes (European Union)|JIS (Japan)",
              ],
            ],
          },
          {
            title: "Category pens",
            columns: ["Category", "Projection Pen", "Cut Pen"],
            rows: [
              ["Beams", "Pen 4", "Pen 10"],
              ["Ceilings", "Pen 4", "Pen 6"],
              ["Columns", "Pen 4", "Pen 10"],
              ["Doors", "Pen 4", "Pen 6"],
              ["Floors", "Pen 4", "Pen 10"],
              ["Footings", "Pen 4", "Pen 10"],
              ["Masses", "Pen 4", "Pen 4"],
              ["Railings", "Pen 6", "Pen 10"],
              ["Roofs", "Pen 4", "Pen 10"],
              ["Stairs", "Pen 4", "Pen 10"],
              ["Walls", "Pen 4", "Pen 10"],
              ["Windows", "Pen 4", "Pen 6"],
            ],
            tools: [],
            selectable: false,
          },
          {
            title: "Apply to project",
            fields: [
              ["Adapt Line Weights", true, "check"],
              ["Adapt Object Styles", true, "check"],
              ["Adapt Project Units", true, "check"],
            ],
          },
        ],
      },
      {
        name: "Dimensions & Annotations",
        sections: [
          {
            title: "Drawing standard",
            fields: [
              [
                "Standard Preset",
                "ISO (International)",
                "select",
                "NBR (Brasil — ABNT)|ISO (International)|ANSI / AIA (United States)|EN / Eurocodes (European Union)|JIS (Japan)",
              ],
            ],
          },
          {
            title: "Dimension style",
            fields: [
              ["Dimension Terminator", "45° Oblique Stroke (Tick)", "read"],
              [
                "Dimension Text Placement",
                "Above dimension line (continuous)",
                "read",
              ],
              ["Witness Line Overshoot", "3.0 mm", "read"],
              ["Witness Line Gap", "2.0 mm", "read"],
              ["Nominal Text Height", "2.5 mm", "read"],
              [
                "Level Marker Symbol",
                "Standard elevation marker triangle",
                "read",
              ],
            ],
          },
          {
            title: "Apply to project",
            fields: [
              ["Adapt Line Weights", true, "check"],
              ["Adapt Object Styles", true, "check"],
              ["Adapt Project Units", true, "check"],
            ],
          },
        ],
      },
    ],
    actions: ["Reset to NBR Defaults", "OK", "Cancel", "Apply"],
    variants: [
      "NBR, ANSI/AIA, EN and JIS use the same pages with their own preset measurements.",
    ],
    native: "technical-standards",
    sourceLabel: "standards.rs:271",
    url: "https://github.com/acpvarchitects/BIMCraft/blob/43d993d48737bea4ae95c88ba87caec9ffdd2ff5/crates/ui-egui/src/standards.rs#L271",
    revisionLabel: "Family Editor fork · 43d993d48",
  },
  {
    id: "materials",
    sourceId: "materials",
    title: "Materials",
    context: "Manage · Sample House",
    group: "Graphics and annotation",
    source: "properties.rs:3699",
    layout: "navigator",
    summary:
      "Keep the project materials list and the selected brick’s texture together. Put mapping controls beside the pattern and texture settings, with Favorites accessible from the selected material.",
    pages: [
      {
        name: "Overview",
        sections: [
          {
            title: "Project materials",
            options: [
              "Brick",
              "Ceramic tile",
              "Concrete",
              "Concrete block",
              "Copper",
              "Fabric",
              "Glass",
              "Gypsum board",
              "Insulation",
              "Membrane",
              "Metal",
              "Plaster",
              "Porcelain",
              "PVC",
              "Roof tiles",
              "Screed",
              "Timber",
            ],
            selected: 0,
            multiple: false,
          },
          {
            title: "Brick",
            fields: [
              ["Name", "Brick", "text"],
              ["Color", "#B25C46", "color"],
              ["Transparency (%)", "0", "number"],
              [
                "Cut Pattern",
                "Brick",
                "select",
                "None|Solid Fill|Brick|Concrete|Diagonal|Crosshatch",
              ],
              [
                "Surface Pattern",
                "Brick",
                "select",
                "None|Solid Fill|Brick|Concrete|Diagonal|Crosshatch",
              ],
              [
                "Texture",
                "Brick",
                "select",
                "None|Brick|Block|Boards|Concrete|Picture…",
              ],
            ],
          },
          {
            title: "Texture mapping",
            fields: [
              ["Tile Width", "900", "number"],
              ["Tile Height", "600", "number"],
              ["Texture Angle", "0", "number"],
              ["Texture Offset Across", "0", "number"],
              ["Texture Offset Up", "0", "number"],
            ],
          },
          {
            title: "Material tools",
            columns: ["Operation"],
            rows: [],
            tools: ["New", "Delete", "Save to Favorites", "Favorites…"],
            selectable: false,
          },
        ],
      },
    ],
    actions: ["Close"],
    preview: "brick",
    variants: [
      "Texture mapping is shown only for a textured material. Picture… offers a local file picker.",
    ],
    sourceLabel: "properties.rs:3699",
    url: "https://github.com/acpvarchitects/BIMCraft/blob/43d993d48737bea4ae95c88ba87caec9ffdd2ff5/crates/ui-egui/src/properties.rs#L3699",
    revisionLabel: "Family Editor fork · 43d993d48",
    native: "materials-brick",
  },
  {
    id: "background-grids",
    sourceId: "background-grid-settings",
    title: "Background Grids",
    context: "Level 1 · Working grid",
    group: "Graphics and annotation",
    source: "background_grid.rs:98",
    layout: "form",
    summary:
      "Pair the X and Y controls and give both grids the same section structure. Put rotation last because it affects both grids.",
    pages: [
      {
        name: "Overview",
        sections: [
          {
            title: "Visibility",
            fields: [["Show grids", true, "check"]],
          },
          {
            title: "Main grid",
            fields: [
              ["Main grid", true, "check"],
              ["Main spacing X (mm)", "1000", "number"],
              ["Main spacing Y (mm)", "1000", "number"],
              ["Main grid colour", "#767676", "color"],
              ["Main grid pen", "2", "number"],
            ],
          },
          {
            title: "Subgrid",
            fields: [
              ["Subgrid", true, "check"],
              ["Subgrid divisions X", "5", "number"],
              ["Subgrid divisions Y", "5", "number"],
              ["Subgrid colour", "#B8B8B8", "color"],
              ["Subgrid pen", "1", "number"],
            ],
          },
          {
            title: "Orientation",
            fields: [["Grid rotation (°)", "0", "number"]],
          },
        ],
      },
    ],
    actions: ["OK", "Apply", "Cancel"],
    variants: [
      "View-controlled settings show the template that owns them and are read-only; a View Template can edit its own grid draft.",
    ],
    sourceLabel: "background_grid.rs:98",
    url: "https://github.com/acpvarchitects/BIMCraft/blob/43d993d48737bea4ae95c88ba87caec9ffdd2ff5/crates/ui-egui/src/background_grid.rs#L98",
    revisionLabel: "Family Editor fork · 43d993d48",
  },
  {
    id: "graphic-display-options",
    sourceId: "graphic-display-options",
    title: "Graphic Display Options",
    context: "3D view · {3D}",
    group: "Graphics and annotation",
    source: "display.rs:67",
    layout: "form",
    summary:
      "Keep model outlines and ambient shadows in separate groups so the view styling can be tested with Apply.",
    pages: [
      {
        name: "Overview",
        sections: [
          {
            title: "Model Display",
            fields: [
              [
                "Silhouettes",
                "<None>",
                "select",
                "<None>|Wide Lines|Thin Lines",
              ],
            ],
          },
          {
            title: "Shadows",
            fields: [["Show Ambient Shadows", false, "check"]],
          },
        ],
      },
    ],
    actions: ["OK", "Cancel", "Apply"],
    sourceLabel: "display.rs:67",
    url: "https://github.com/acpvarchitects/BIMCraft/blob/43d993d48737bea4ae95c88ba87caec9ffdd2ff5/crates/ui-egui/src/display.rs#L67",
    revisionLabel: "Family Editor fork · 43d993d48",
  },
  {
    id: "visibility-graphics",
    sourceId: "visibility-graphics",
    title: "Visibility/Graphics Overrides for Level 1",
    context: "Project view · Floor plan",
    group: "Graphics and annotation",
    source: "graphics.rs:353",
    layout: "table",
    summary:
      "Use one column rhythm for all category tables. Keep visibility, projection, cut and per-view settings visible while category details scroll.",
    pages: [
      {
        name: "Model Categories",
        sections: [
          {
            title: "Category name search",
            fields: [["Category name search", "", "text"]],
          },
          {
            title: "Model categories",
            columns: [
              "Category",
              "Visibility",
              "Projection Lines",
              "Projection Patterns",
              "Transparency",
              "Cut Lines",
              "Cut Patterns",
              "Halftone",
              "Detail Level",
            ],
            rows: [
              [
                "Walls",
                "Visible",
                "By Category",
                "By Category",
                "0%",
                "By Category",
                "By Category",
                "Off",
                "By View",
              ],
              [
                "Doors",
                "Visible",
                "By Category",
                "By Category",
                "0%",
                "By Category",
                "By Category",
                "Off",
                "By View",
              ],
              [
                "Doors › Opening",
                "Visible",
                "By Category",
                "By Category",
                "0%",
                "By Category",
                "By Category",
                "Off",
                "By View",
              ],
            ],
            tools: ["All", "None", "Invert", "Object Styles…"],
            selectable: true,
          },
        ],
      },
      {
        name: "Annotation Categories",
        sections: [
          {
            title: "Category name search",
            fields: [["Category name search", "", "text"]],
          },
          {
            title: "Annotation categories",
            columns: ["Category", "Visibility", "Projection Lines", "Halftone"],
            rows: [
              ["Dimensions", "Visible", "By Category", "Off"],
              ["Grids", "Visible", "By Category", "Off"],
              ["Rooms Tags", "Visible", "By Category", "Off"],
            ],
            tools: ["All", "None", "Invert", "Object Styles…"],
            selectable: true,
          },
        ],
      },
      {
        name: "Imported Categories",
        sections: [
          {
            title: "Layers this view shows of each drawing",
            columns: ["Drawing", "Layer", "Visibility"],
            rows: [
              ["Survey.dwg", "A-BOUNDARY", "Visible"],
              ["Survey.dwg", "A-TEXT", "Hidden"],
            ],
            tools: [],
            selectable: true,
          },
        ],
      },
      {
        name: "Filters",
        sections: [
          {
            title: "Add filter",
            fields: [
              ["Add filter", "<Pick>", "select", "<Pick>|Exterior walls"],
            ],
          },
          {
            title: "Applied filters",
            columns: ["Filter", "Visibility", "Projection Lines", "Cut Lines"],
            rows: [["Exterior walls", "Visible", "By Category", "By Category"]],
            tools: ["Remove", "Move Up", "Move Down"],
            selectable: true,
          },
        ],
      },
      {
        name: "Elements",
        sections: [
          {
            title: "Element overrides",
            columns: ["Element", "Visibility", "Projection Lines", "Cut Lines"],
            rows: [["Wall 100007", "Visible", "By Category", "By Category"]],
            tools: ["Add Selected", "Remove"],
            selectable: true,
          },
        ],
      },
      {
        name: "Design Options",
        sections: [
          {
            title: "Options shown in this view",
            fields: [["Façade", "Primary", "select", "Primary|Brick|Timber"]],
          },
        ],
      },
    ],
    actions: ["OK", "Cancel", "Apply"],
    variants: [
      "Family views show Model Categories and Annotation Categories only.",
      "A view template omits Elements and returns changes to its own draft. A view following a template shows which categories are controlled by it.",
    ],
    sourceLabel: "graphics.rs:353",
    url: "https://github.com/acpvarchitects/BIMCraft/blob/43d993d48737bea4ae95c88ba87caec9ffdd2ff5/crates/ui-egui/src/graphics.rs#L353",
    revisionLabel: "Family Editor fork · 43d993d48",
  },
  {
    id: "vg-projection-lines",
    sourceId: "vg-cell",
    title: "Line Graphics",
    context: "Visibility/Graphics · Walls · Projection",
    group: "Graphics and annotation",
    source: "graphics.rs:1083",
    layout: "form",
    summary:
      "Show the selected graphics cell and its inherited pen beside the override. Keep clear and apply operations in the small editor’s footer.",
    pages: [
      {
        name: "Overview",
        sections: [
          {
            title: "Projection lines",
            fields: [
              [
                "Pattern",
                "<By Category>",
                "select",
                "<By Category>|Solid|Dash|Dash Dot",
              ],
              ["Color", "#303030", "color"],
              ["Weight", "4", "number"],
            ],
          },
        ],
      },
    ],
    actions: ["Clear Overrides", "OK", "Cancel"],
    preview: "line",
    sourceLabel: "graphics.rs:1083",
    url: "https://github.com/acpvarchitects/BIMCraft/blob/43d993d48737bea4ae95c88ba87caec9ffdd2ff5/crates/ui-egui/src/graphics.rs#L1083",
    revisionLabel: "Family Editor fork · 43d993d48",
  },
  {
    id: "vg-cut-lines",
    sourceId: "vg-cell",
    title: "Line Graphics",
    context: "Visibility/Graphics · Walls · Cut",
    group: "Graphics and annotation",
    source: "graphics.rs:1083",
    layout: "form",
    summary:
      "Show the selected graphics cell and its inherited pen beside the override. Keep clear and apply operations in the small editor’s footer.",
    pages: [
      {
        name: "Overview",
        sections: [
          {
            title: "Cut lines",
            fields: [
              [
                "Pattern",
                "<By Category>",
                "select",
                "<By Category>|Solid|Dash|Dash Dot",
              ],
              ["Color", "#303030", "color"],
              ["Weight", "10", "number"],
            ],
          },
        ],
      },
    ],
    actions: ["Clear Overrides", "OK", "Cancel"],
    preview: "line",
    sourceLabel: "graphics.rs:1083",
    url: "https://github.com/acpvarchitects/BIMCraft/blob/43d993d48737bea4ae95c88ba87caec9ffdd2ff5/crates/ui-egui/src/graphics.rs#L1083",
    revisionLabel: "Family Editor fork · 43d993d48",
  },
  {
    id: "vg-projection-patterns",
    sourceId: "vg-cell",
    title: "Pattern Graphics",
    context: "Visibility/Graphics · Walls · Projection",
    group: "Graphics and annotation",
    source: "graphics.rs:1083",
    layout: "form",
    summary:
      "Separate foreground and background controls so an inherited layer is distinct from a layer explicitly set to <None>.",
    pages: [
      {
        name: "Overview",
        sections: [
          {
            title: "Projection fill",
            fields: [["Color", "#B0B0AA", "color"]],
          },
          {
            title: "Foreground",
            fields: [
              ["Override", true, "check"],
              [
                "Pattern",
                "<None>",
                "select",
                "<None>|Solid Fill|Diagonal|Concrete|Brick",
              ],
              ["Color", "#70706D", "color"],
            ],
          },
          {
            title: "Background",
            fields: [
              ["Override", false, "check"],
              [
                "Pattern",
                "<None>",
                "select",
                "<None>|Solid Fill|Diagonal|Concrete|Brick",
              ],
              ["Color", "#FFFFFF", "color"],
            ],
          },
          {
            title: "Inheritance",
            text: "Unchecked layers inherit; <None> hides a layer.",
          },
        ],
      },
    ],
    actions: ["Clear Overrides", "OK", "Cancel"],
    preview: "pattern",
    sourceLabel: "graphics.rs:1083",
    url: "https://github.com/acpvarchitects/BIMCraft/blob/43d993d48737bea4ae95c88ba87caec9ffdd2ff5/crates/ui-egui/src/graphics.rs#L1083",
    revisionLabel: "Family Editor fork · 43d993d48",
  },
  {
    id: "vg-cut-patterns",
    sourceId: "vg-cell",
    title: "Pattern Graphics",
    context: "Visibility/Graphics · Walls · Cut",
    group: "Graphics and annotation",
    source: "graphics.rs:1083",
    layout: "form",
    summary:
      "Separate foreground and background controls so an inherited layer is distinct from a layer explicitly set to <None>.",
    pages: [
      {
        name: "Overview",
        sections: [
          {
            title: "Cut fill",
            fields: [["Color", "#B0B0AA", "color"]],
          },
          {
            title: "Foreground",
            fields: [
              ["Override", true, "check"],
              [
                "Pattern",
                "Concrete",
                "select",
                "<None>|Solid Fill|Diagonal|Concrete|Brick",
              ],
              ["Color", "#70706D", "color"],
            ],
          },
          {
            title: "Background",
            fields: [
              ["Override", false, "check"],
              [
                "Pattern",
                "<None>",
                "select",
                "<None>|Solid Fill|Diagonal|Concrete|Brick",
              ],
              ["Color", "#FFFFFF", "color"],
            ],
          },
          {
            title: "Inheritance",
            text: "Unchecked layers inherit; <None> hides a layer.",
          },
        ],
      },
    ],
    actions: ["Clear Overrides", "OK", "Cancel"],
    preview: "pattern",
    sourceLabel: "graphics.rs:1083",
    url: "https://github.com/acpvarchitects/BIMCraft/blob/43d993d48737bea4ae95c88ba87caec9ffdd2ff5/crates/ui-egui/src/graphics.rs#L1083",
    revisionLabel: "Family Editor fork · 43d993d48",
  },
  {
    id: "vg-transparency",
    sourceId: "vg-cell",
    title: "Surface Transparency",
    context: "Visibility/Graphics · Walls · Projection",
    group: "Graphics and annotation",
    source: "graphics.rs:1083",
    layout: "form",
    summary:
      "Use one percentage control with the scoped category visible above it.",
    pages: [
      {
        name: "Overview",
        sections: [
          {
            title: "Surface",
            fields: [["Transparency (%)", "0", "number"]],
          },
        ],
      },
    ],
    actions: ["Clear Overrides", "OK", "Cancel"],
    sourceLabel: "graphics.rs:1083",
    url: "https://github.com/acpvarchitects/BIMCraft/blob/43d993d48737bea4ae95c88ba87caec9ffdd2ff5/crates/ui-egui/src/graphics.rs#L1083",
    revisionLabel: "Family Editor fork · 43d993d48",
  },
  {
    id: "view-filters",
    sourceId: "view-filters",
    title: "Filters",
    context: "View · Rule-based filters",
    group: "Graphics and annotation",
    source: "graphics.rs:482",
    layout: "navigator",
    summary:
      "Keep names and category selection beside the rule table so the applied scope stays visible when editing a rule.",
    pages: [
      {
        name: "Overview",
        sections: [
          {
            title: "Filters",
            options: ["Exterior walls", "Concrete floors"],
            selected: 0,
            multiple: false,
          },
          {
            title: "Selected filter",
            fields: [
              ["Name", "Exterior walls", "text"],
              ["Walls", true, "check"],
              ["Floors", false, "check"],
            ],
          },
          {
            title: "Rules",
            columns: ["Parameter", "Operator", "Value"],
            rows: [["Type", "contains", "Exterior"]],
            tools: ["New", "Delete", "Add Rule", "Remove"],
            selectable: true,
          },
        ],
      },
    ],
    actions: ["Close"],
    sourceLabel: "graphics.rs:482",
    url: "https://github.com/acpvarchitects/BIMCraft/blob/43d993d48737bea4ae95c88ba87caec9ffdd2ff5/crates/ui-egui/src/graphics.rs#L482",
    revisionLabel: "Family Editor fork · 43d993d48",
  },
  {
    id: "line-weights",
    sourceId: "line-weights",
    title: "Line Weights",
    context: "Manage · Pen widths",
    group: "Graphics and annotation",
    source: "lineweights.rs:128",
    layout: "table",
    summary:
      "Make the scale comparison a matrix with pen numbers as the fixed axis. Keep annotation widths separate because they are independent of the model view scale.",
    pages: [
      {
        name: "Model Line Weights",
        sections: [
          {
            title: "Widths on paper (mm)",
            columns: ["Pen", "1:10", "1:20", "1:50", "1:100", "1:200", "1:500"],
            rows: [
              ["1", "0.18", "0.15", "0.12", "0.10", "0.08", "0.07"],
              ["2", "0.23", "0.19", "0.15", "0.13", "0.11", "0.09"],
              ["3", "0.27", "0.22", "0.18", "0.15", "0.13", "0.10"],
              ["4", "0.32", "0.27", "0.21", "0.18", "0.15", "0.12"],
              ["5", "0.36", "0.30", "0.24", "0.20", "0.17", "0.13"],
              ["6", "0.39", "0.33", "0.26", "0.22", "0.18", "0.15"],
              ["7", "0.44", "0.37", "0.30", "0.25", "0.21", "0.17"],
              ["8", "0.50", "0.42", "0.33", "0.28", "0.24", "0.19"],
              ["9", "0.53", "0.45", "0.36", "0.30", "0.25", "0.20"],
              ["10", "0.62", "0.52", "0.42", "0.35", "0.29", "0.23"],
              ["11", "0.71", "0.60", "0.48", "0.40", "0.34", "0.27"],
              ["12", "0.89", "0.75", "0.59", "0.50", "0.42", "0.33"],
              ["13", "1.24", "1.05", "0.83", "0.70", "0.59", "0.47"],
              ["14", "1.78", "1.50", "1.19", "1.00", "0.84", "0.67"],
              ["15", "2.49", "2.09", "1.66", "1.40", "1.18", "0.94"],
              ["16", "3.56", "2.99", "2.38", "2.00", "1.68", "1.34"],
            ],
            tools: [],
            selectable: true,
          },
          {
            title: "Scale columns",
            fields: [
              ["Add Scale", "1:20", "select", "1:10|1:20|1:25|1:75|1:500"],
            ],
          },
        ],
      },
      {
        name: "Annotation Line Weights",
        sections: [
          {
            title: "Widths on paper (mm)",
            columns: ["Pen", "Width"],
            rows: [
              ["1", "0.10"],
              ["2", "0.13"],
              ["3", "0.15"],
              ["4", "0.18"],
              ["5", "0.20"],
              ["6", "0.22"],
              ["7", "0.25"],
              ["8", "0.28"],
              ["9", "0.30"],
              ["10", "0.35"],
              ["11", "0.40"],
              ["12", "0.50"],
              ["13", "0.70"],
              ["14", "1.00"],
              ["15", "1.40"],
              ["16", "2.00"],
            ],
            tools: [],
            selectable: true,
          },
        ],
      },
    ],
    actions: ["Reset", "OK", "Cancel", "Apply"],
    preview: "line",
    sourceLabel: "lineweights.rs:128",
    url: "https://github.com/acpvarchitects/BIMCraft/blob/43d993d48737bea4ae95c88ba87caec9ffdd2ff5/crates/ui-egui/src/lineweights.rs#L128",
    revisionLabel: "Family Editor fork · 43d993d48",
  },
  {
    id: "line-styles",
    sourceId: "line-styles",
    title: "Line Styles",
    context: "Manage · Detail lines",
    group: "Graphics and annotation",
    source: "linestyles.rs:315",
    layout: "table",
    summary:
      "Separate style definitions from repeating patterns. Give names, pen widths, colors and samples aligned columns.",
    pages: [
      {
        name: "Styles",
        sections: [
          {
            title: "Line styles",
            columns: ["Name", "Weight", "Color", "Pattern"],
            rows: [
              ["Thin Lines", "4", "#303030", "Solid"],
              ["Wide Lines", "10", "#303030", "Solid"],
              ["Hidden Lines", "4", "#303030", "Dash"],
            ],
            tools: ["New Style"],
            selectable: true,
          },
        ],
      },
      {
        name: "Patterns",
        sections: [
          {
            title: "Line patterns",
            columns: ["Name", "Segments", "Preview"],
            rows: [
              ["Solid", "Continuous", "Solid"],
              ["Dash", "Dash · Space", "Dash"],
              ["Dash Dot", "Dash · Space · Dot · Space", "Dash Dot"],
            ],
            tools: ["New Pattern"],
            selectable: true,
          },
        ],
      },
    ],
    actions: ["OK", "Cancel", "Apply"],
    preview: "line",
    sourceLabel: "linestyles.rs:315",
    url: "https://github.com/acpvarchitects/BIMCraft/blob/43d993d48737bea4ae95c88ba87caec9ffdd2ff5/crates/ui-egui/src/linestyles.rs#L315",
    revisionLabel: "Family Editor fork · 43d993d48",
  },
  {
    id: "line-pattern-creator",
    sourceId: "line-pattern-creator",
    title: "Line Pattern Creator",
    context: "Line Styles · New or edit pattern",
    group: "Graphics and annotation",
    source: "linestyles/creator.rs:109",
    layout: "table",
    summary:
      "Keep the preview attached to the segment editor. Show names and paper-space lengths together so repeating geometry can be checked as it is assembled.",
    pages: [
      {
        name: "Overview",
        sections: [
          {
            title: "Pattern",
            fields: [
              ["Pattern Name", "Dash Dot", "text"],
              ["Curve preview", false, "check"],
              ["Zoom", "100", "number"],
            ],
          },
          {
            title: "Segments · mm on paper",
            columns: ["Type", "Length"],
            rows: [
              ["Dash", "4"],
              ["Space", "2"],
              ["Dot", "0"],
              ["Space", "2"],
            ],
            tools: ["Add Segment", "Remove"],
            selectable: true,
          },
          {
            title: "Selected segment",
            fields: [
              ["Type", "Dash", "select", "Dash|Space|Dot|Text"],
              ["Length", "4", "number"],
            ],
          },
        ],
      },
    ],
    actions: ["Save Pattern", "Cancel Pattern"],
    preview: "line",
    variants: [
      "Count, spacing, frequency, amplitude and size are exposed by applicable segment types; Text edits a label in bundled IBM Plex Sans.",
    ],
    sourceLabel: "linestyles/creator.rs:109",
    url: "https://github.com/acpvarchitects/BIMCraft/blob/43d993d48737bea4ae95c88ba87caec9ffdd2ff5/crates/ui-egui/src/linestyles/creator.rs#L109",
    revisionLabel: "Family Editor fork · 43d993d48",
  },
  {
    id: "fill-patterns",
    sourceId: "fill-patterns",
    title: "Fill Patterns",
    context: "Manage · Project patterns",
    group: "Graphics and annotation",
    source: "fillpatterns.rs:706",
    layout: "table",
    summary:
      "Compare drafting and model fills from a single list and keep import and export next to the patterns they affect.",
    pages: [
      {
        name: "Overview",
        sections: [
          {
            title: "Pattern target",
            fields: [["Type", "Drafting", "select", "Drafting|Model"]],
          },
          {
            title: "Patterns",
            columns: ["Name", "Target", "Preview"],
            rows: [
              ["Solid Fill", "Drafting", "Solid"],
              ["Diagonal", "Drafting", "45° parallel"],
              ["Brick", "Model", "Running bond"],
            ],
            tools: ["Simple Lines", "Custom", "Import...", "Export..."],
            selectable: true,
          },
        ],
      },
    ],
    actions: ["OK", "Cancel", "Apply"],
    preview: "pattern",
    sourceLabel: "fillpatterns.rs:706",
    url: "https://github.com/acpvarchitects/BIMCraft/blob/43d993d48737bea4ae95c88ba87caec9ffdd2ff5/crates/ui-egui/src/fillpatterns.rs#L706",
    revisionLabel: "Family Editor fork · 43d993d48",
  },
  {
    id: "fill-pattern-type-properties",
    sourceId: "fill-patterns",
    title: "Type Properties",
    context: "Fill Patterns · Filled Region",
    group: "Graphics and annotation",
    source: "fillpatterns.rs:706",
    layout: "form",
    summary:
      "Keep the filled-region appearance together before navigating to the shared pattern library.",
    pages: [
      {
        name: "Overview",
        sections: [
          {
            title: "Filled region type",
            fields: [
              ["Name", "Diagonal Hatch", "text"],
              [
                "Foreground Pattern",
                "Diagonal",
                "select",
                "None|Solid Fill|Diagonal|Brick",
              ],
              ["Foreground Color", "#5B5650", "color"],
              [
                "Background Pattern",
                "None",
                "select",
                "None|Solid Fill|Diagonal",
              ],
              ["Background Color", "#FFFFFF", "color"],
              ["Masking", false, "check"],
            ],
          },
          {
            title: "Patterns",
            columns: ["Action"],
            rows: [],
            tools: ["Fill Patterns…"],
            selectable: false,
          },
        ],
      },
    ],
    actions: ["OK", "Cancel", "Apply"],
    preview: "pattern",
    sourceLabel: "fillpatterns.rs:706",
    url: "https://github.com/acpvarchitects/BIMCraft/blob/43d993d48737bea4ae95c88ba87caec9ffdd2ff5/crates/ui-egui/src/fillpatterns.rs#L706",
    revisionLabel: "Family Editor fork · 43d993d48",
  },
  {
    id: "fill-pattern-selection-preview",
    sourceId: "fill-patterns",
    title: "Fill Patterns",
    context: "Custom pattern · Selected drawing lines",
    group: "Graphics and annotation",
    source: "fillpatterns.rs:709",
    layout: "form",
    summary:
      "Show the repeated tile alongside the inferred dimensions before choosing whether to keep it or pick again.",
    pages: [
      {
        name: "Overview",
        sections: [
          {
            title: "New pattern",
            fields: [
              ["Name", "Detail Hatch", "text"],
              ["Type", "Drafting", "select", "Drafting|Model"],
              ["Width", "600", "number"],
              ["Height", "300", "number"],
            ],
          },
          {
            title: "Line families",
            columns: ["Angle", "Spacing"],
            rows: [
              ["45°", "100 mm"],
              ["135°", "100 mm"],
            ],
            tools: ["Add Line", "Done"],
            selectable: true,
          },
        ],
      },
    ],
    actions: ["OK", "Pick Again", "Cancel"],
    preview: "pattern",
    sourceLabel: "fillpatterns.rs:709",
    url: "https://github.com/acpvarchitects/BIMCraft/blob/43d993d48737bea4ae95c88ba87caec9ffdd2ff5/crates/ui-egui/src/fillpatterns.rs#L709",
    revisionLabel: "Family Editor fork · 43d993d48",
  },
  {
    id: "grid-type-properties",
    sourceId: "grid-type-properties",
    title: "Type Properties",
    context: "System Family · Grid",
    group: "Graphics and annotation",
    source: "gridtypes.rs:67",
    layout: "form",
    summary:
      "Put the grid line and its bubble text in separate groups. Keep the active type visible when changing the writing on every grid of that type.",
    pages: [
      {
        name: "Overview",
        sections: [
          {
            title: "Type",
            fields: [
              ["Family", "Grid", "read"],
              ["Type", "Grid", "select", "Grid|Duplicate"],
            ],
          },
          {
            title: "Type actions",
            columns: ["Action"],
            rows: [],
            tools: ["Duplicate…", "Rename…"],
            selectable: false,
          },
          {
            title: "Graphics",
            fields: [
              ["Line Pattern", "Dash Dot", "select", "Solid|Dash|Dash Dot"],
              ["Line Weight", "4", "number"],
              ["Color", "#496E8B", "color"],
            ],
          },
          {
            title: "Text",
            fields: [
              ["Text Font", "IBM Plex Sans", "text"],
              ["Text Size", "2.5", "number"],
              ["Bold", false, "check"],
              ["Italic", false, "check"],
              ["Underline", false, "check"],
              ["Width Factor", "1", "number"],
            ],
          },
        ],
      },
    ],
    actions: ["OK", "Cancel", "Apply"],
    preview: "line",
    sourceLabel: "gridtypes.rs:67",
    url: "https://github.com/acpvarchitects/BIMCraft/blob/43d993d48737bea4ae95c88ba87caec9ffdd2ff5/crates/ui-egui/src/gridtypes.rs#L67",
    revisionLabel: "Family Editor fork · 43d993d48",
  },
  {
    id: "dimension-type-properties",
    sourceId: "dimension-type-properties",
    title: "Type Properties",
    context: "System Family · Dimension",
    group: "Graphics and annotation",
    source: "dimtypes.rs:89",
    layout: "form",
    summary:
      "Separate the dimension string, witness geometry, text, and format while keeping the active type readable above them.",
    pages: [
      {
        name: "Overview",
        sections: [
          {
            title: "Type",
            fields: [
              ["Family", "Dimension", "read"],
              ["Type", "Linear", "select", "Linear|Duplicate"],
            ],
          },
          {
            title: "Type actions",
            columns: ["Action"],
            rows: [],
            tools: ["Duplicate…", "Rename…"],
            selectable: false,
          },
          {
            title: "Graphics",
            fields: [
              [
                "Dimension String Type",
                "Continuous",
                "select",
                "Continuous|Baseline|Ordinate",
              ],
              [
                "Tick Mark",
                "Diagonal",
                "select",
                "Diagonal|Arrow|Open Arrow|Dot|None",
              ],
              ["Tick Mark Size", "2", "number"],
              ["Line Weight", "4", "number"],
              ["Tick Mark Line Weight", "4", "number"],
              ["Dimension Line Extension", "1", "number"],
              ["Color", "#24201E", "color"],
              ["Center Marks", false, "check"],
            ],
          },
          {
            title: "Witness lines",
            fields: [
              [
                "Witness Line Control",
                "Gap to Element",
                "select",
                "Gap to Element|Fixed to Dimension Line",
              ],
              ["Witness Line Length", "5", "number"],
              ["Witness Line Gap to Element", "1", "number"],
              ["Witness Line Extension", "2", "number"],
              ["Baseline Spacing", "8", "number"],
            ],
          },
          {
            title: "Text",
            fields: [
              ["Text Font", "IBM Plex Sans", "text"],
              ["Text Size", "2.5", "number"],
              ["Text Offset", "1", "number"],
              ["Bold", false, "check"],
              ["Italic", false, "check"],
              ["Underline", false, "check"],
              ["Width Factor", "1", "number"],
              [
                "Text Background",
                "Transparent",
                "select",
                "Opaque|Transparent",
              ],
              [
                "Read Convention",
                "Up, then Left",
                "select",
                "Up, then Left|Up, then Right",
              ],
            ],
          },
          {
            title: "Units",
            fields: [
              [
                "Units Format",
                "Use Project Settings",
                "select",
                "Use Project Settings|Millimetres|Metres",
              ],
              [
                "Decimal Places",
                "As the units show",
                "select",
                "As the units show|0|1|2|3",
              ],
              ["Radius Symbol", "R", "text"],
              ["Diameter Symbol", "Ø", "text"],
              ["Equality Text", "EQ", "text"],
            ],
          },
        ],
      },
    ],
    actions: ["OK", "Cancel", "Apply"],
    preview: "dimension",
    sourceLabel: "dimtypes.rs:89",
    url: "https://github.com/acpvarchitects/BIMCraft/blob/43d993d48737bea4ae95c88ba87caec9ffdd2ff5/crates/ui-egui/src/dimtypes.rs#L89",
    revisionLabel: "Family Editor fork · 43d993d48",
  },
  {
    id: "dimension-text",
    sourceId: "dimension-text",
    title: "Dimension Text",
    context: "Annotation · Dimension segment",
    group: "Graphics and annotation",
    source: "dimtypes.rs:300",
    layout: "form",
    summary:
      "Keep the segment reference above the overrides. Stack labels in reading order around the value being overridden.",
    pages: [
      {
        name: "Overview",
        sections: [
          {
            title: "Segment 1",
            fields: [
              ["Prefix", "", "text"],
              ["Suffix", "", "text"],
              ["Above", "", "text"],
              ["Below", "", "text"],
              ["Replace With Text", "", "text"],
            ],
          },
        ],
      },
    ],
    actions: ["OK", "Cancel"],
    preview: "dimension",
    variants: [
      "The chain editor shows Segment N; a whole-dimension edit uses the same fields without the segment label.",
    ],
    sourceLabel: "dimtypes.rs:300",
    url: "https://github.com/acpvarchitects/BIMCraft/blob/43d993d48737bea4ae95c88ba87caec9ffdd2ff5/crates/ui-egui/src/dimtypes.rs#L300",
    revisionLabel: "Family Editor fork · 43d993d48",
  },
  {
    id: "text-type-properties",
    sourceId: "text-type-properties",
    title: "Type Properties",
    context: "System Family · Text",
    group: "Graphics and annotation",
    source: "notes.rs:528",
    layout: "form",
    summary:
      "Group border and background separately from typeface and text size to keep paper-space styling easy to scan.",
    pages: [
      {
        name: "Overview",
        sections: [
          {
            title: "Type",
            fields: [
              ["Family", "Text", "read"],
              ["Type", "Text 2.5 mm", "select", "Text 2.5 mm|Duplicate"],
            ],
          },
          {
            title: "Type actions",
            columns: ["Action"],
            rows: [],
            tools: ["Duplicate…", "Rename…"],
            selectable: false,
          },
          {
            title: "Graphics",
            fields: [
              ["Color", "#24201E", "color"],
              ["Border Line Weight", "4", "number"],
              ["Show Border", false, "check"],
              ["Background", "Transparent", "select", "Transparent|Opaque"],
            ],
          },
          {
            title: "Text",
            fields: [
              ["Text Font", "IBM Plex Sans", "text"],
              ["Text Size", "2.5", "number"],
              ["Bold", false, "check"],
              ["Italic", false, "check"],
              ["Underline", false, "check"],
              ["Width Factor", "1", "number"],
            ],
          },
        ],
      },
    ],
    actions: ["OK", "Cancel", "Apply"],
    sourceLabel: "notes.rs:528",
    url: "https://github.com/acpvarchitects/BIMCraft/blob/43d993d48737bea4ae95c88ba87caec9ffdd2ff5/crates/ui-egui/src/notes.rs#L528",
    revisionLabel: "Family Editor fork · 43d993d48",
  },
  {
    id: "spot-coordinate-type-properties",
    sourceId: "spot-type-properties",
    title: "Type Properties",
    context: "System Family · Spot Coordinates",
    group: "Graphics and annotation",
    source: "spots.rs:122",
    layout: "form",
    summary:
      "Keep leader and symbol geometry above text style, then collect coordinate origin and the two stacked values in one group.",
    pages: [
      {
        name: "Overview",
        sections: [
          {
            title: "Type",
            fields: [
              ["Family", "Spot Coordinate", "read"],
              [
                "Type",
                "Spot Coordinate",
                "select",
                "Spot Coordinate|Duplicate",
              ],
            ],
          },
          {
            title: "Type actions",
            columns: ["Action"],
            rows: [],
            tools: ["Duplicate…", "Rename…"],
            selectable: false,
          },
          {
            title: "Graphics",
            fields: [
              ["Rotate with Component", false, "check"],
              [
                "Leader Arrowhead",
                "None",
                "select",
                "None|Arrow|Open Arrow|Dot",
              ],
              ["Arrowhead Size", "2", "number"],
              ["Leader Line Weight", "4", "number"],
              ["Leader Arrowhead Line Weight", "4", "number"],
              ["Leader Color", "#24201E", "color"],
              ["Symbol", "None", "select", "None|Cross|Target"],
              ["Symbol Size", "3", "number"],
            ],
          },
          {
            title: "Text",
            fields: [
              ["Text Font", "IBM Plex Sans", "text"],
              ["Text Size", "2.5", "number"],
              ["Text Offset from Leader", "1", "number"],
              ["Text Offset from Symbol", "1", "number"],
              ["Text Color", "#24201E", "color"],
            ],
          },
          {
            title: "Coordinates",
            fields: [
              [
                "Coordinate Origin",
                "Survey Point",
                "select",
                "Project Base Point|Survey Point|Internal Origin",
              ],
              [
                "Top Value",
                "North / South",
                "select",
                "North / South|East / West|None",
              ],
              [
                "Bottom Value",
                "East / West",
                "select",
                "North / South|East / West|None",
              ],
              ["North / South Indicator", "N ", "text"],
              ["East / West Indicator", "E ", "text"],
              ["Include Elevation", true, "check"],
              ["Elevation Indicator", "EL ", "text"],
            ],
          },
        ],
      },
    ],
    actions: ["OK", "Cancel", "Apply"],
    sourceLabel: "spots.rs:122",
    url: "https://github.com/acpvarchitects/BIMCraft/blob/43d993d48737bea4ae95c88ba87caec9ffdd2ff5/crates/ui-egui/src/spots.rs#L122",
    revisionLabel: "Family Editor fork · 43d993d48",
  },
  {
    id: "underlay-settings",
    sourceId: "underlay-settings",
    title: "Underlay Settings: Level 1",
    context: "Floor plan · Working underlay",
    group: "Graphics and annotation",
    source: "underlay.rs:359",
    layout: "form",
    summary:
      "Keep referenced view, draw order and positioning together. Make it explicit that the underlay is a working aid and is excluded from output.",
    pages: [
      {
        name: "Overview",
        sections: [
          {
            title: "View",
            fields: [
              ["Show Underlay", true, "check"],
              ["View", "Level 2", "select", "<None>|Level 2|Section 1|North"],
            ],
          },
          {
            title: "Appearance",
            fields: [
              ["Color", "#8290A0", "color"],
              ["Show fills and patterns", false, "check"],
              ["Hide annotation", true, "check"],
              [
                "Draw",
                "Behind the view",
                "select",
                "Behind the view|In front of the view",
              ],
            ],
          },
          {
            title: "Position",
            columns: ["Operation"],
            rows: [],
            tools: ["Move", "Rotate", "Reset Position"],
            selectable: false,
          },
          {
            title: "Output",
            text: "The underlay is not printed or exported.",
          },
        ],
      },
    ],
    actions: ["Close"],
    variants: [
      "The active view may be a plan, section or elevation. A missing source is shown as <Missing>.",
    ],
    sourceLabel: "underlay.rs:359",
    url: "https://github.com/acpvarchitects/BIMCraft/blob/43d993d48737bea4ae95c88ba87caec9ffdd2ff5/crates/ui-egui/src/underlay.rs#L359",
    revisionLabel: "Family Editor fork · 43d993d48",
  },
  {
    id: "favorites",
    sourceId: "favorites",
    title: "Favorites",
    context: "Manage · Personal library",
    group: "Project settings",
    source: "favorites.rs:112",
    layout: "navigator",
    summary:
      "Separate saved materials and families. Keep Add to Project and Remove on the selected item so library changes are distinct from project imports.",
    pages: [
      {
        name: "Materials",
        sections: [
          {
            title: "Favorite materials",
            columns: ["Name", "Texture"],
            rows: [
              ["Brick", "Brick"],
              ["Concrete", "Concrete"],
            ],
            tools: ["Add to Project", "Remove"],
            selectable: true,
          },
        ],
      },
      {
        name: "Families",
        sections: [
          {
            title: "Favorite families",
            columns: ["Name", "Category"],
            rows: [["Cabinet", "Generic Models"]],
            tools: ["Add to Project", "Remove"],
            selectable: true,
          },
        ],
      },
    ],
    actions: ["Close"],
    preview: "brick",
    sourceLabel: "favorites.rs:112",
    url: "https://github.com/acpvarchitects/BIMCraft/blob/43d993d48737bea4ae95c88ba87caec9ffdd2ff5/crates/ui-egui/src/favorites.rs#L112",
    revisionLabel: "Family Editor fork · 43d993d48",
  },
  {
    id: "classification-manager",
    sourceId: "classification-manager",
    title: "Classification Manager",
    context: "Manage · Project classification",
    group: "Project data",
    source: "classification.rs:312",
    layout: "navigator",
    summary:
      "Keep setup, hands-on coding and reviewed suggestions distinct. Show loaded table and selection scope before assigning codes.",
    pages: [
      {
        name: "System",
        sections: [
          {
            title: "Classification system",
            fields: [
              [
                "Classification system",
                "Uniclass 2015",
                "select",
                "Uniclass 2015|OmniClass|ABNT NBR 15965",
              ],
              ["Edition", "", "text"],
            ],
          },
          {
            title: "Classification tables",
            columns: ["Name", "Status"],
            rows: [
              ["Elements/functions", "not loaded"],
              ["Products", "not loaded"],
            ],
            tools: ["Load Table…", "Remove", "Load Parameters"],
            selectable: true,
          },
        ],
      },
      {
        name: "By Hand",
        sections: [
          {
            title: "Assign a code",
            fields: [
              [
                "Table",
                "Elements/functions",
                "select",
                "Elements/functions|Products",
              ],
              ["Search", "", "text"],
            ],
          },
          {
            title: "Codes",
            columns: ["Code", "Description"],
            rows: [["EF_25", "Wall and barrier elements"]],
            tools: ["Next Unclassified"],
            selectable: true,
          },
        ],
      },
      {
        name: "AI Agent",
        sections: [
          {
            title: "Review proposals",
            fields: [
              ["Status", "No proposals", "read"],
              ["Accept from confidence", "80", "number"],
              ["Or paste an answer", "", "area"],
            ],
          },
          {
            title: "Proposals",
            columns: ["Element or type", "Suggested code", "Confidence"],
            rows: [],
            tools: [
              "Assistant settings",
              "Copy Brief",
              "Tick by Confidence",
              "Discard",
            ],
            selectable: true,
          },
        ],
      },
    ],
    actions: [],
    variants: [
      "This is a resizable palette window with a title-bar close control and no footer in the source. An active agent can be cancelled, and proposed classifications require review.",
    ],
    sourceLabel: "classification.rs:312",
    url: "https://github.com/acpvarchitects/BIMCraft/blob/43d993d48737bea4ae95c88ba87caec9ffdd2ff5/crates/ui-egui/src/classification.rs#L312",
    revisionLabel: "Family Editor fork · 43d993d48",
    kind: "nonmodal",
  },
  {
    id: "location",
    sourceId: "coordinates",
    title: "Location",
    context: "Manage · Project coordinates",
    group: "Project settings",
    source: "coordinates.rs:1246",
    layout: "navigator",
    summary:
      "Keep active location and coordinates readable as distinct values. Separate changing the project transform from conversion scratch work.",
    pages: [
      {
        name: "Locations",
        sections: [
          {
            title: "Locations",
            columns: [
              "Name",
              "East",
              "North",
              "Elevation",
              "Angle to true north",
            ],
            rows: [["Internal", "0.000", "0.000", "0.000", "0.000°"]],
            tools: ["New", "Delete"],
            selectable: true,
          },
          {
            title: "Active location",
            fields: [
              ["Survey Point", "0.000, 0.000, 0.000", "read"],
              ["Angle to true north", "0.000°", "read"],
            ],
          },
        ],
      },
      {
        name: "Points",
        sections: [
          {
            title: "Model points",
            columns: ["Point", "X", "Y", "Z"],
            rows: [
              ["Internal Origin", "0", "0", "0"],
              ["Project Base Point", "0", "0", "0"],
              ["Survey Point", "0", "0", "0"],
            ],
            tools: [],
            selectable: true,
          },
        ],
      },
      {
        name: "Map System",
        sections: [
          {
            title: "Map system",
            fields: [
              ["Search", "", "text"],
              ["Coordinate system", "Not set", "read"],
            ],
          },
        ],
      },
      {
        name: "Manage",
        sections: [
          {
            title: "Specify Coordinates at Point",
            fields: [
              ["East", "0", "number"],
              ["North", "0", "number"],
              ["Elevation", "0", "number"],
              ["Set it too", false, "check"],
            ],
          },
          {
            title: "Operations",
            columns: ["Action"],
            rows: [],
            tools: [
              "Pick Point and Specify",
              "Acquire",
              "Pick in the View",
              "Rotate Project North",
              "Reset Coordinates…",
            ],
            selectable: false,
          },
        ],
      },
      {
        name: "Convert",
        sections: [
          {
            title: "Convert coordinates",
            fields: [
              ["From", "Internal", "select", "Internal|Shared"],
              ["To", "Shared", "select", "Internal|Shared"],
              ["East", "0", "number"],
              ["North", "0", "number"],
              ["Elevation", "0", "number"],
            ],
          },
          {
            title: "Result",
            columns: ["East", "North", "Elevation"],
            rows: [["0.000", "0.000", "0.000"]],
            tools: ["Copy"],
            selectable: false,
          },
        ],
      },
    ],
    actions: ["OK", "Cancel", "Apply"],
    sourceLabel: "coordinates.rs:1246",
    url: "https://github.com/acpvarchitects/BIMCraft/blob/43d993d48737bea4ae95c88ba87caec9ffdd2ff5/crates/ui-egui/src/coordinates.rs#L1246",
    revisionLabel: "Family Editor fork · 43d993d48",
  },
  {
    id: "reset-coordinates",
    sourceId: "coordinates-reset",
    title: "Reset Coordinates",
    context: "Location · Confirm project coordinate reset",
    group: "Project settings",
    source: "coordinates.rs:1332",
    layout: "prompt",
    summary:
      "Put the reset effects before the confirmation. Distinguish coordinate changes from element movement.",
    pages: [
      {
        name: "Overview",
        sections: [
          {
            title: "Reset the project's coordinates?",
            text: "The active location, Project Base Point and Survey Point return to the internal origin.",
          },
          {
            title: "Effects",
            items: [
              "The active location has no offset or turn and a scale of 1.",
              "The model stays in place. Other locations and the map system are retained.",
              "Links placed by base points or shared coordinates are pinned where they stand, if present.",
              "Undo restores the previous coordinates.",
            ],
          },
        ],
      },
    ],
    actions: ["Reset", "Cancel"],
    sourceLabel: "coordinates.rs:1332",
    url: "https://github.com/acpvarchitects/BIMCraft/blob/43d993d48737bea4ae95c88ba87caec9ffdd2ff5/crates/ui-egui/src/coordinates.rs#L1332",
    revisionLabel: "Family Editor fork · 43d993d48",
  },
  {
    id: "project-parameters",
    sourceId: "project-parameters",
    title: "Project Parameters",
    context: "Manage · Model data bindings",
    group: "Project data",
    source: "parameters.rs:688",
    layout: "navigator",
    summary:
      "Keep parameter definition, category assignment and transfer in separate pages. Preserve the editable draft and its batch operations.",
    pages: [
      {
        name: "Parameters",
        sections: [
          {
            title: "Parameter definitions",
            columns: ["Name", "Type of Parameter", "Instance/Type", "Source"],
            rows: [
              ["Finish Height", "Length", "Instance", "Project"],
              ["Accessible", "Yes/No", "Instance", "Project"],
            ],
            tools: [
              "Add Parameter",
              "Import...",
              "Export...",
              "Rename",
              "Batch Actions",
            ],
            selectable: true,
          },
        ],
      },
      {
        name: "Categories",
        sections: [
          {
            title: "Category bindings",
            columns: ["Category", "Parameter", "Scope"],
            rows: [
              ["Rooms", "Finish Height", "Instance"],
              ["Rooms", "Accessible", "Instance"],
            ],
            tools: ["Load Parameters"],
            selectable: true,
          },
        ],
      },
      {
        name: "Families",
        sections: [
          {
            title: "Source family",
            fields: [["Family", "Cabinet", "select", "Cabinet|Base Cabinet"]],
          },
          {
            title: "Family parameters",
            columns: ["Name", "Type of Parameter", "Instance/Type", "Formula"],
            rows: [
              ["Width", "Length", "Type", ""],
              ["Height", "Length", "Type", "Width / 2"],
            ],
            tools: [],
            selectable: true,
          },
          {
            title: "Transfer To",
            columns: ["Family Name", "Category Name"],
            rows: [["Base Cabinet", "Casework"]],
            tools: ["Apply", "Clear"],
            selectable: true,
          },
        ],
      },
      {
        name: "Transfer",
        sections: [
          {
            title: "Batch actions",
            columns: ["Parameter", "Target"],
            rows: [["Finish Height", "Project"]],
            tools: [
              "Duplicate Checked",
              "Delete Checked",
              "Make Project Parameters",
              "Purge Unused",
              "Merge",
            ],
            selectable: true,
          },
          {
            title: "Import",
            fields: [
              ["Category Mapping", "Rooms", "select", "Rooms|Leave Out"],
            ],
          },
        ],
      },
      {
        name: "Dictionaries",
        sections: [
          {
            title: "Dictionary in use",
            fields: [
              ["Dictionary", "<None>", "select", "<None>|Office Parameters"],
            ],
          },
          {
            title: "Dictionary actions",
            columns: ["Action"],
            rows: [],
            tools: [
              "New Dictionary...",
              "Open Dictionary...",
              "Remove from Project",
              "Save Dictionary",
              "Merge File...",
            ],
            selectable: false,
          },
        ],
      },
    ],
    actions: ["Discard Changes", "Apply", "Close"],
    variants: [
      "Families uses Clear / Apply / Close.",
      "Import Review previews additions and mappings before Import or Cancel Import.",
    ],
    sourceLabel: "parameters.rs:688",
    url: "https://github.com/acpvarchitects/BIMCraft/blob/43d993d48737bea4ae95c88ba87caec9ffdd2ff5/crates/ui-egui/src/parameters.rs#L688",
    revisionLabel: "Family Editor fork · 43d993d48",
  },
  {
    id: "project-parameters-import",
    sourceId: "project-parameters",
    title: "Project Parameters",
    context: "Import review · Category mapping",
    group: "Project data",
    source: "parameters.rs:688",
    layout: "report",
    summary:
      "Show the target mapping and consequence for each imported row before review is accepted.",
    pages: [
      {
        name: "Overview",
        sections: [
          {
            title: "Review import",
            columns: [
              "Parameter",
              "Source category",
              "Target category",
              "Action",
            ],
            rows: [
              ["Finish Height", "Rooms", "Rooms", "Create"],
              ["Accessible", "Rooms", "Rooms", "Existing"],
            ],
            tools: ["Cancel Import", "Import"],
            selectable: true,
          },
          {
            title: "Category Mapping",
            fields: [["Rooms", "Rooms", "select", "Choose...|Rooms|Leave Out"]],
          },
        ],
      },
    ],
    actions: ["Discard Changes", "Apply", "Close"],
    sourceLabel: "parameters.rs:688",
    url: "https://github.com/acpvarchitects/BIMCraft/blob/43d993d48737bea4ae95c88ba87caec9ffdd2ff5/crates/ui-egui/src/parameters.rs#L688",
    revisionLabel: "Family Editor fork · 43d993d48",
  },
  {
    id: "phasing",
    sourceId: "phasing",
    title: "Phasing",
    context: "Manage · Project phases",
    group: "Project settings",
    source: "phasing.rs:258",
    layout: "navigator",
    summary:
      "Make phase ordering easy to scan and keep filter behavior separate from graphic overrides.",
    pages: [
      {
        name: "Project Phasing",
        sections: [
          {
            title: "Phases, in order",
            columns: ["Phase"],
            rows: [["Existing"], ["New Construction"]],
            tools: ["New", "Rename", "Delete", "Move Up", "Move Down"],
            selectable: true,
          },
          {
            title: "Selected phase",
            fields: [["Name", "New Construction", "text"]],
          },
        ],
      },
      {
        name: "Phase Filters",
        sections: [
          {
            title: "Phase filter",
            fields: [
              ["Phase filter", "Show All", "select", "Show All|Show Complete"],
              ["New filter", "", "text"],
            ],
          },
          {
            title: "Phase states",
            columns: ["Status", "Presentation"],
            rows: [
              ["New", "By Category"],
              ["Existing", "Overridden"],
              ["Demolished", "Overridden"],
              ["Temporary", "Overridden"],
            ],
            tools: ["Add", "Delete"],
            selectable: true,
          },
        ],
      },
      {
        name: "Graphic Overrides",
        sections: [
          {
            title: "Status",
            options: ["New", "Existing", "Demolished", "Temporary"],
            selected: 0,
            multiple: false,
          },
          {
            title: "Overrides",
            fields: [
              ["Projection Color", "#777777", "color"],
              [
                "Line Pattern",
                "<By Category>",
                "select",
                "<By Category>|Solid|Dash",
              ],
              ["Halftone", false, "check"],
            ],
          },
          {
            title: "Override tools",
            columns: ["Action"],
            rows: [],
            tools: ["Reset"],
            selectable: false,
          },
        ],
      },
    ],
    actions: ["Close"],
    sourceLabel: "phasing.rs:258",
    url: "https://github.com/acpvarchitects/BIMCraft/blob/43d993d48737bea4ae95c88ba87caec9ffdd2ff5/crates/ui-egui/src/phasing.rs#L258",
    revisionLabel: "Family Editor fork · 43d993d48",
  },
  {
    id: "design-options",
    sourceId: "design-options",
    title: "Design Options",
    context: "Manage · Option sets",
    group: "Project settings",
    source: "phasing.rs:318",
    layout: "navigator",
    summary:
      "Keep the containing set, selected option and primary designation in view. Put option naming beside the related actions.",
    pages: [
      {
        name: "Overview",
        sections: [
          {
            title: "Option set",
            fields: [["Option set", "Façade", "select", "Façade"]],
          },
          {
            title: "Options",
            columns: ["Option", "Role"],
            rows: [
              ["Brick", "Primary"],
              ["Timber", "Secondary"],
            ],
            tools: ["New Set", "New Option", "Make Primary", "Delete"],
            selectable: true,
          },
          {
            title: "Selected option",
            fields: [["Name", "Brick", "text"]],
          },
        ],
      },
    ],
    actions: ["Close"],
    sourceLabel: "phasing.rs:318",
    url: "https://github.com/acpvarchitects/BIMCraft/blob/43d993d48737bea4ae95c88ba87caec9ffdd2ff5/crates/ui-egui/src/phasing.rs#L318",
    revisionLabel: "Family Editor fork · 43d993d48",
  },
  {
    id: "view-templates",
    sourceId: "view-templates",
    title: "View Templates",
    context: "View · Template management",
    group: "Project settings",
    source: "templates.rs:306",
    layout: "navigator",
    summary:
      "Keep compatible templates next to a worksheet of controlled groups. Group the read-only settings that follow a template separately from editable ones.",
    pages: [
      {
        name: "Overview",
        sections: [
          {
            title: "View Type",
            fields: [
              [
                "View Type",
                "Floor Plan",
                "select",
                "Floor Plan|Ceiling Plan|Section|Elevation|3D View",
              ],
            ],
          },
          {
            title: "Templates",
            options: ["Architectural Plan", "Presentation Plan"],
            selected: 0,
            multiple: false,
          },
          {
            title: "Settings",
            columns: ["Parameter", "Value", "Include"],
            rows: [
              ["Scale", "1:100", "Yes"],
              ["Detail Level", "Fine", "Yes"],
              ["Visual Style", "Hidden Line", "Yes"],
              ["View Range", "Edit…", "Yes"],
              ["Visibility/Graphics Overrides", "Edit…", "Yes"],
              ["Background Grids", "Edit…", "No"],
            ],
            tools: ["New", "Duplicate…", "Rename…", "Delete"],
            selectable: true,
          },
        ],
      },
    ],
    actions: ["OK", "Cancel", "Apply"],
    variants: [
      "Assign View Template shows <None> and chooses a compatible template for the active view; a separate mode applies template properties to the view.",
    ],
    sourceLabel: "templates.rs:306",
    url: "https://github.com/acpvarchitects/BIMCraft/blob/43d993d48737bea4ae95c88ba87caec9ffdd2ff5/crates/ui-egui/src/templates.rs#L306",
    revisionLabel: "Family Editor fork · 43d993d48",
  },
  {
    id: "view-template-range",
    sourceId: "view-template-range",
    title: "View Range",
    context: "View Templates · Floor plan",
    group: "Project settings",
    source: "templates.rs:738",
    layout: "form",
    summary:
      "Keep the four elevations in vertical order with a consistent offset scale, including the inherited Level Above setting.",
    pages: [
      {
        name: "Overview",
        sections: [
          {
            title: "Offsets from the plan's level",
            fields: [
              ["Top", "Level Above", "text"],
              ["Cut Plane (mm)", "1200", "number"],
              ["Bottom (mm)", "0", "number"],
              ["View Depth (mm)", "0", "number"],
            ],
          },
        ],
      },
    ],
    actions: ["OK", "Cancel"],
    sourceLabel: "templates.rs:738",
    url: "https://github.com/acpvarchitects/BIMCraft/blob/43d993d48737bea4ae95c88ba87caec9ffdd2ff5/crates/ui-egui/src/templates.rs#L738",
    revisionLabel: "Family Editor fork · 43d993d48",
  },
  {
    id: "keyboard-shortcuts",
    sourceId: "shortcuts",
    title: "Keyboard Shortcuts",
    context: "Manage · User shortcuts",
    group: "Project settings",
    source: "shortcuts.rs:531",
    layout: "table",
    summary:
      "Align commands, shortcuts and conflict state in one searchable list. Keep file import/export separated from editing a binding.",
    pages: [
      {
        name: "Overview",
        sections: [
          {
            title: "Find a command",
            fields: [["Search", "", "text"]],
          },
          {
            title: "Commands",
            columns: ["Command", "Shortcut"],
            rows: [
              ["Wall", "WA"],
              ["Visibility/Graphics", "VG"],
              ["Keyboard Shortcuts", "KS"],
              ["Measure", "DI"],
            ],
            tools: ["Load File...", "Add Shortcut", "Restore Defaults", "Edit"],
            selectable: true,
          },
        ],
      },
    ],
    actions: ["Close"],
    variants: [
      "Inline Add and Edit have their own Save and Cancel controls. Restoring defaults appears when custom shortcuts exist.",
    ],
    sourceLabel: "shortcuts.rs:531",
    url: "https://github.com/acpvarchitects/BIMCraft/blob/43d993d48737bea4ae95c88ba87caec9ffdd2ff5/crates/ui-egui/src/shortcuts.rs#L531",
    revisionLabel: "Family Editor fork · 43d993d48",
  },
  {
    id: "snaps",
    sourceId: "snaps",
    title: "Snaps",
    context: "Manage · Drawing aids",
    group: "Project settings",
    source: "properties.rs:4192",
    layout: "form",
    summary:
      "Separate object snaps from alignment guides and grid snapping. Keep angle steps next to the object snaps they constrain.",
    pages: [
      {
        name: "Overview",
        sections: [
          {
            title: "Object Snaps",
            fields: [
              ["Endpoints", true, "check"],
              ["Midpoints", true, "check"],
              ["Intersections", true, "check"],
              ["Centers", true, "check"],
              ["Perpendicular", true, "check"],
              ["Quadrants", true, "check"],
              ["Tangents", true, "check"],
              ["Nearest", true, "check"],
              ["Annotation Anchors", true, "check"],
              ["Point Cloud Points", true, "check"],
              ["Angle steps", "Off", "select", "Off|15°|30°|45°|90°"],
            ],
          },
          {
            title: "Guides",
            fields: [
              ["Alignment Guides", true, "check"],
              ["Snap tolerance (px)", "8", "number"],
              ["Guide style", "Refined", "select", "Refined|Classic"],
              ["Guides from grids", true, "check"],
              ["Mark on hover (0.45 s)", false, "check"],
              ["Guides from the whole model", false, "check"],
            ],
          },
          {
            title: "Grid",
            fields: [["Grid snapping", false, "check"]],
          },
        ],
      },
    ],
    actions: ["Close"],
    sourceLabel: "properties.rs:4192",
    url: "https://github.com/acpvarchitects/BIMCraft/blob/43d993d48737bea4ae95c88ba87caec9ffdd2ff5/crates/ui-egui/src/properties.rs#L4192",
    revisionLabel: "Family Editor fork · 43d993d48",
  },
  {
    id: "new-schedule",
    sourceId: "new-schedule",
    title: "New Schedule",
    context: "View · Schedule/Quantities",
    group: "Project data",
    source: "properties.rs:4461",
    layout: "prompt",
    summary:
      "Put category before the editable initial name because the category provides that name.",
    pages: [
      {
        name: "Overview",
        sections: [
          {
            title: "Schedule",
            fields: [
              [
                "Category",
                "Rooms",
                "select",
                "Rooms|Walls|Doors|Windows|Floors",
              ],
              ["Name", "Room Schedule", "text"],
            ],
          },
        ],
      },
    ],
    actions: ["OK", "Cancel"],
    sourceLabel: "properties.rs:4461",
    url: "https://github.com/acpvarchitects/BIMCraft/blob/43d993d48737bea4ae95c88ba87caec9ffdd2ff5/crates/ui-egui/src/properties.rs#L4461",
    revisionLabel: "Family Editor fork · 43d993d48",
  },
  {
    id: "schedule-properties",
    sourceId: "schedule-properties",
    title: "Schedule Properties: Room Finishes",
    context: "Room schedule · Sample House",
    group: "Project data",
    source: "properties.rs:4537",
    layout: "navigator",
    summary:
      "Place available and scheduled fields side by side with the ordering tools. Keep the selected calculation and totals in the same field scope.",
    pages: [
      {
        name: "Fields",
        sections: [
          {
            title: "Available fields",
            options: ["Level", "Perimeter"],
            selected: 0,
            multiple: false,
          },
          {
            title: "Scheduled fields (in order)",
            columns: ["Field", "Type", "Calculate totals"],
            rows: [
              ["Number", "Text", "No"],
              ["Name", "Text", "No"],
              ["Area", "Area", "Yes"],
              ["Finish Height", "Length", "No"],
              ["Accessible", "Yes/No", "No"],
              ["Paint", "Area", "Yes"],
            ],
            tools: [
              "Add",
              "Remove",
              "Move Up",
              "Move Down",
              "Calculated Value",
            ],
            selectable: true,
          },
          {
            title: "Selected field · Paint",
            fields: [
              ["Heading", "Paint", "text"],
              ["Calculate totals", true, "check"],
              ["Formula", "Perimeter * Finish Height / 1e6", "text"],
            ],
          },
        ],
      },
      {
        name: "Filter",
        sections: [
          {
            title: "Filters",
            columns: ["Field", "Operator", "Value"],
            rows: [["Level", "equals", "Level 1"]],
            tools: ["Add Filter", "Remove"],
            selectable: true,
          },
        ],
      },
      {
        name: "Sorting/Grouping",
        sections: [
          {
            title: "Sort order",
            columns: ["Sort by", "Order"],
            rows: [["Number", "Ascending"]],
            tools: ["Add Sort", "Remove"],
            selectable: true,
          },
          {
            title: "Grouping",
            fields: [["Itemize every instance", true, "check"]],
          },
        ],
      },
    ],
    actions: ["Close"],
    variants: [
      "Calculated Value inline editor fields are Name, Type and Formula, with OK/Cancel. Schedule fields update immediately.",
    ],
    sourceLabel: "properties.rs:4537",
    url: "https://github.com/acpvarchitects/BIMCraft/blob/43d993d48737bea4ae95c88ba87caec9ffdd2ff5/crates/ui-egui/src/properties.rs#L4537",
    revisionLabel: "Family Editor fork · 43d993d48",
  },
  {
    id: "type-properties-wall",
    sourceId: "type-properties",
    title: "Type Properties",
    context: "System Family · Walls",
    group: "Model types",
    source: "properties.rs:3484",
    layout: "form",
    summary:
      "Keep the active type and its duplication action above the settings that apply to every element of that type.",
    pages: [
      {
        name: "Overview",
        sections: [
          {
            title: "Type",
            fields: [
              ["Family", "Walls", "read"],
              ["Type", "Exterior - 300mm", "select", "Exterior - 300mm"],
            ],
          },
          {
            title: "Type actions",
            columns: ["Action"],
            rows: [],
            tools: ["Duplicate…", "Rename…"],
            selectable: false,
          },
          {
            title: "Construction",
            fields: [["Width (mm)", "300", "number"]],
          },
          {
            title: "Layers",
            columns: ["Function", "Material", "Thickness (mm)"],
            rows: [["Structure", "Brick", "300"]],
            tools: ["Add", "Remove", "Move Up", "Move Down"],
            selectable: true,
          },
        ],
      },
    ],
    actions: ["OK", "Cancel", "Apply"],
    variants: [
      "Curtain wall types show Layout (Edit…) and read-only Thickness instead of a layer stack.",
      "Wall layers run Out to In.",
    ],
    sourceLabel: "properties.rs:3484",
    url: "https://github.com/acpvarchitects/BIMCraft/blob/43d993d48737bea4ae95c88ba87caec9ffdd2ff5/crates/ui-egui/src/properties.rs#L3484",
    revisionLabel: "Family Editor fork · 43d993d48",
  },
  {
    id: "type-properties-floor",
    sourceId: "type-properties",
    title: "Type Properties",
    context: "System Family · Floors",
    group: "Model types",
    source: "properties.rs:3484",
    layout: "form",
    summary:
      "Keep the active type and its duplication action above the settings that apply to every element of that type.",
    pages: [
      {
        name: "Overview",
        sections: [
          {
            title: "Type",
            fields: [
              ["Family", "Floors", "read"],
              ["Type", "Generic - 150mm", "select", "Generic - 150mm"],
            ],
          },
          {
            title: "Type actions",
            columns: ["Action"],
            rows: [],
            tools: ["Duplicate…", "Rename…"],
            selectable: false,
          },
          {
            title: "Construction",
            fields: [["Default Thickness (mm)", "150", "number"]],
          },
          {
            title: "Layers",
            columns: ["Function", "Material", "Thickness (mm)"],
            rows: [["Structure", "Concrete", "150"]],
            tools: ["Add", "Remove", "Move Up", "Move Down"],
            selectable: true,
          },
        ],
      },
    ],
    actions: ["OK", "Cancel", "Apply"],
    variants: ["Floor layers are ordered Up to Down and can be variable."],
    sourceLabel: "properties.rs:3484",
    url: "https://github.com/acpvarchitects/BIMCraft/blob/43d993d48737bea4ae95c88ba87caec9ffdd2ff5/crates/ui-egui/src/properties.rs#L3484",
    revisionLabel: "Family Editor fork · 43d993d48",
  },
  {
    id: "type-properties-roof",
    sourceId: "type-properties",
    title: "Type Properties",
    context: "System Family · Roofs",
    group: "Model types",
    source: "properties.rs:3484",
    layout: "form",
    summary:
      "Keep the active type and its duplication action above the settings that apply to every element of that type.",
    pages: [
      {
        name: "Overview",
        sections: [
          {
            title: "Type",
            fields: [
              ["Family", "Roofs", "read"],
              ["Type", "Generic Roof", "select", "Generic Roof"],
            ],
          },
          {
            title: "Type actions",
            columns: ["Action"],
            rows: [],
            tools: ["Duplicate…", "Rename…"],
            selectable: false,
          },
          {
            title: "Construction",
            fields: [["Thickness (mm)", "300", "number"]],
          },
          {
            title: "Layers",
            columns: ["Function", "Material", "Thickness (mm)"],
            rows: [["Structure", "Roof tiles", "300"]],
            tools: ["Add", "Remove", "Move Up", "Move Down"],
            selectable: true,
          },
        ],
      },
    ],
    actions: ["OK", "Cancel", "Apply"],
    variants: ["Roof layers can be variable."],
    sourceLabel: "properties.rs:3484",
    url: "https://github.com/acpvarchitects/BIMCraft/blob/43d993d48737bea4ae95c88ba87caec9ffdd2ff5/crates/ui-egui/src/properties.rs#L3484",
    revisionLabel: "Family Editor fork · 43d993d48",
  },
  {
    id: "type-properties-ceiling",
    sourceId: "type-properties",
    title: "Type Properties",
    context: "System Family · Ceilings",
    group: "Model types",
    source: "properties.rs:3484",
    layout: "form",
    summary:
      "Keep the active type and its duplication action above the settings that apply to every element of that type.",
    pages: [
      {
        name: "Overview",
        sections: [
          {
            title: "Type",
            fields: [
              ["Family", "Ceilings", "read"],
              ["Type", "Tile 600 x 600", "select", "Tile 600 x 600"],
            ],
          },
          {
            title: "Type actions",
            columns: ["Action"],
            rows: [],
            tools: ["Duplicate…", "Rename…"],
            selectable: false,
          },
          {
            title: "Construction",
            fields: [["Thickness (mm)", "20", "number"]],
          },
          {
            title: "Layers",
            columns: ["Function", "Material", "Thickness (mm)"],
            rows: [["Structure", "Gypsum board", "20"]],
            tools: ["Add", "Remove", "Move Up", "Move Down"],
            selectable: true,
          },
          {
            title: "Tile grid",
            fields: [["Tile Size (mm)", "600", "number"]],
          },
        ],
      },
    ],
    actions: ["OK", "Cancel", "Apply"],
    sourceLabel: "properties.rs:3484",
    url: "https://github.com/acpvarchitects/BIMCraft/blob/43d993d48737bea4ae95c88ba87caec9ffdd2ff5/crates/ui-egui/src/properties.rs#L3484",
    revisionLabel: "Family Editor fork · 43d993d48",
  },
  {
    id: "type-properties-doors",
    sourceId: "type-properties",
    title: "Type Properties",
    context: "System Family · Doors",
    group: "Model types",
    source: "properties.rs:3484",
    layout: "form",
    summary:
      "Keep the active type and its duplication action above the settings that apply to every element of that type.",
    pages: [
      {
        name: "Overview",
        sections: [
          {
            title: "Type",
            fields: [
              ["Family", "Doors", "read"],
              ["Type", "Single 800 x 2100", "select", "Single 800 x 2100"],
            ],
          },
          {
            title: "Type actions",
            columns: ["Action"],
            rows: [],
            tools: ["Duplicate…", "Rename…"],
            selectable: false,
          },
          {
            title: "Dimensions",
            fields: [
              ["Width (mm)", "800", "number"],
              ["Height (mm)", "2100", "number"],
            ],
          },
        ],
      },
    ],
    actions: ["OK", "Cancel", "Apply"],
    sourceLabel: "properties.rs:3484",
    url: "https://github.com/acpvarchitects/BIMCraft/blob/43d993d48737bea4ae95c88ba87caec9ffdd2ff5/crates/ui-egui/src/properties.rs#L3484",
    revisionLabel: "Family Editor fork · 43d993d48",
  },
  {
    id: "type-properties-window",
    sourceId: "type-properties",
    title: "Type Properties",
    context: "System Family · Windows",
    group: "Model types",
    source: "properties.rs:3484",
    layout: "form",
    summary:
      "Keep the active type and its duplication action above the settings that apply to every element of that type.",
    pages: [
      {
        name: "Overview",
        sections: [
          {
            title: "Type",
            fields: [
              ["Family", "Windows", "read"],
              ["Type", "Fixed 600 x 900", "select", "Fixed 600 x 900"],
            ],
          },
          {
            title: "Type actions",
            columns: ["Action"],
            rows: [],
            tools: ["Duplicate…", "Rename…"],
            selectable: false,
          },
          {
            title: "Dimensions",
            fields: [
              ["Width (mm)", "600", "number"],
              ["Height (mm)", "900", "number"],
            ],
          },
          {
            title: "Construction",
            fields: [["Default Sill Height (mm)", "900", "number"]],
          },
        ],
      },
    ],
    actions: ["OK", "Cancel", "Apply"],
    sourceLabel: "properties.rs:3484",
    url: "https://github.com/acpvarchitects/BIMCraft/blob/43d993d48737bea4ae95c88ba87caec9ffdd2ff5/crates/ui-egui/src/properties.rs#L3484",
    revisionLabel: "Family Editor fork · 43d993d48",
  },
  {
    id: "type-properties-columns",
    sourceId: "type-properties",
    title: "Type Properties",
    context: "System Family · Columns",
    group: "Model types",
    source: "properties.rs:3484",
    layout: "form",
    summary:
      "Keep the active type and its duplication action above the settings that apply to every element of that type.",
    pages: [
      {
        name: "Overview",
        sections: [
          {
            title: "Type",
            fields: [
              ["Family", "Columns", "read"],
              ["Type", "Concrete Column", "select", "Concrete Column"],
            ],
          },
          {
            title: "Type actions",
            columns: ["Action"],
            rows: [],
            tools: ["Duplicate…", "Rename…"],
            selectable: false,
          },
          {
            title: "Dimensions",
            fields: [
              ["Width (mm)", "300", "number"],
              ["Depth (mm)", "300", "number"],
            ],
          },
        ],
      },
    ],
    actions: ["OK", "Cancel", "Apply"],
    sourceLabel: "properties.rs:3484",
    url: "https://github.com/acpvarchitects/BIMCraft/blob/43d993d48737bea4ae95c88ba87caec9ffdd2ff5/crates/ui-egui/src/properties.rs#L3484",
    revisionLabel: "Family Editor fork · 43d993d48",
  },
  {
    id: "type-properties-structural",
    sourceId: "type-properties",
    title: "Type Properties",
    context: "System Family · Structural Columns and Footings",
    group: "Model types",
    source: "properties.rs:3484",
    layout: "form",
    summary:
      "Keep the active type and its duplication action above the settings that apply to every element of that type.",
    pages: [
      {
        name: "Overview",
        sections: [
          {
            title: "Type",
            fields: [
              ["Family", "Structural Columns and Footings", "read"],
              ["Type", "300 x 300", "select", "300 x 300"],
            ],
          },
          {
            title: "Type actions",
            columns: ["Action"],
            rows: [],
            tools: ["Duplicate…", "Rename…"],
            selectable: false,
          },
          {
            title: "Dimensions",
            fields: [
              ["Width (mm)", "300", "number"],
              ["Depth (mm)", "300", "number"],
            ],
          },
        ],
      },
    ],
    actions: ["OK", "Cancel", "Apply"],
    variants: [
      "Structural columns and isolated footings share width/depth controls; their type libraries are separate.",
    ],
    sourceLabel: "properties.rs:3484",
    url: "https://github.com/acpvarchitects/BIMCraft/blob/43d993d48737bea4ae95c88ba87caec9ffdd2ff5/crates/ui-egui/src/properties.rs#L3484",
    revisionLabel: "Family Editor fork · 43d993d48",
  },
  {
    id: "type-properties-runs",
    sourceId: "type-properties",
    title: "Type Properties",
    context: "System Family · Pipe, Duct and other run categories",
    group: "Model types",
    source: "properties.rs:3484",
    layout: "form",
    summary:
      "Keep the active type and its duplication action above the settings that apply to every element of that type.",
    pages: [
      {
        name: "Overview",
        sections: [
          {
            title: "Type",
            fields: [
              ["Family", "Pipe, Duct and other run categories", "read"],
              ["Type", "Rectangular", "select", "Rectangular"],
            ],
          },
          {
            title: "Type actions",
            columns: ["Action"],
            rows: [],
            tools: ["Duplicate…", "Rename…"],
            selectable: false,
          },
          {
            title: "Dimensions",
            fields: [
              ["Width (mm)", "100", "number"],
              ["Depth (mm)", "100", "number"],
              ["Round", false, "check"],
            ],
          },
          {
            title: "Materials and Finishes",
            fields: [["Material", "Metal", "select", "Metal|PVC|Copper"]],
          },
        ],
      },
    ],
    actions: ["OK", "Cancel", "Apply"],
    variants: [
      "Pipe, duct, conduit, cable tray and other run types use the category's size and material. Round shows the diameter; parts omit the Round control.",
    ],
    sourceLabel: "properties.rs:3484",
    url: "https://github.com/acpvarchitects/BIMCraft/blob/43d993d48737bea4ae95c88ba87caec9ffdd2ff5/crates/ui-egui/src/properties.rs#L3484",
    revisionLabel: "Family Editor fork · 43d993d48",
  },
  {
    id: "type-properties-railing",
    sourceId: "type-properties",
    title: "Type Properties",
    context: "System Family · Railings",
    group: "Model types",
    source: "properties.rs:3484",
    layout: "form",
    summary:
      "Keep the active type and its duplication action above the settings that apply to every element of that type.",
    pages: [
      {
        name: "Overview",
        sections: [
          {
            title: "Type",
            fields: [
              ["Family", "Railings", "read"],
              ["Type", "Guardrail", "select", "Guardrail"],
            ],
          },
          {
            title: "Type actions",
            columns: ["Action"],
            rows: [],
            tools: ["Duplicate…", "Rename…"],
            selectable: false,
          },
          {
            title: "Construction",
            fields: [
              ["Height (mm)", "1100", "number"],
              ["Baluster Spacing (mm)", "100", "number"],
            ],
          },
        ],
      },
    ],
    actions: ["OK", "Cancel", "Apply"],
    sourceLabel: "properties.rs:3484",
    url: "https://github.com/acpvarchitects/BIMCraft/blob/43d993d48737bea4ae95c88ba87caec9ffdd2ff5/crates/ui-egui/src/properties.rs#L3484",
    revisionLabel: "Family Editor fork · 43d993d48",
  },
  {
    id: "type-properties-stair",
    sourceId: "type-properties",
    title: "Type Properties",
    context: "System Family · Stairs",
    group: "Model types",
    source: "properties.rs:3484",
    layout: "form",
    summary:
      "Keep the active type and its duplication action above the settings that apply to every element of that type.",
    pages: [
      {
        name: "Overview",
        sections: [
          {
            title: "Type",
            fields: [
              ["Family", "Stairs", "read"],
              ["Type", "Monolithic", "select", "Monolithic"],
            ],
          },
          {
            title: "Type actions",
            columns: ["Action"],
            rows: [],
            tools: ["Duplicate…", "Rename…"],
            selectable: false,
          },
          {
            title: "Construction",
            fields: [
              ["Monolithic Slab Thickness (mm)", "150", "number"],
              ["Tread Thickness (mm)", "40", "number"],
              ["Riser Thickness (mm)", "20", "number"],
              ["Nosing Length (mm)", "25", "number"],
              ["Stringer Width (mm)", "50", "number"],
              ["Stringer Depth (mm)", "150", "number"],
              ["Middle Stringer Width (mm)", "50", "number"],
              ["Middle Stringer Depth (mm)", "150", "number"],
              ["Spiral Post Diameter (mm)", "100", "number"],
            ],
          },
          {
            title: "Finishes",
            fields: [
              ["Tread Cover Thickness (mm)", "0", "number"],
              ["Riser Cover Thickness (mm)", "0", "number"],
              ["Cover Nosing (mm)", "0", "number"],
              ["Cover Side Overhang (mm)", "0", "number"],
            ],
          },
        ],
      },
    ],
    actions: ["OK", "Cancel", "Apply"],
    variants: ["Construction controls depend on stair construction."],
    sourceLabel: "properties.rs:3484",
    url: "https://github.com/acpvarchitects/BIMCraft/blob/43d993d48737bea4ae95c88ba87caec9ffdd2ff5/crates/ui-egui/src/properties.rs#L3484",
    revisionLabel: "Family Editor fork · 43d993d48",
  },
  {
    id: "type-properties-curtain-panel",
    sourceId: "type-properties",
    title: "Type Properties",
    context: "System Family · Curtain Panels",
    group: "Model types",
    source: "properties.rs:3484",
    layout: "form",
    summary:
      "Keep the active type and its duplication action above the settings that apply to every element of that type.",
    pages: [
      {
        name: "Overview",
        sections: [
          {
            title: "Type",
            fields: [
              ["Family", "Curtain Panels", "read"],
              ["Type", "Glazed", "select", "Glazed"],
            ],
          },
          {
            title: "Type actions",
            columns: ["Action"],
            rows: [],
            tools: ["Duplicate…", "Rename…"],
            selectable: false,
          },
          {
            title: "Dimensions",
            fields: [
              ["Thickness (mm)", "20", "number"],
              ["Offset (mm)", "0", "number"],
            ],
          },
        ],
      },
    ],
    actions: ["OK", "Cancel", "Apply"],
    sourceLabel: "properties.rs:3484",
    url: "https://github.com/acpvarchitects/BIMCraft/blob/43d993d48737bea4ae95c88ba87caec9ffdd2ff5/crates/ui-egui/src/properties.rs#L3484",
    revisionLabel: "Family Editor fork · 43d993d48",
  },
  {
    id: "type-properties-mullions",
    sourceId: "type-properties",
    title: "Type Properties",
    context: "System Family · Mullions and Corner Mullions",
    group: "Model types",
    source: "properties.rs:3484",
    layout: "form",
    summary:
      "Keep the active type and its duplication action above the settings that apply to every element of that type.",
    pages: [
      {
        name: "Overview",
        sections: [
          {
            title: "Type",
            fields: [
              ["Family", "Mullions and Corner Mullions", "read"],
              ["Type", "Rectangular", "select", "Rectangular"],
            ],
          },
          {
            title: "Type actions",
            columns: ["Action"],
            rows: [],
            tools: ["Duplicate…", "Rename…"],
            selectable: false,
          },
          {
            title: "Dimensions",
            fields: [
              ["Width (mm)", "50", "number"],
              ["Depth (mm)", "100", "number"],
              ["X Offset (mm)", "0", "number"],
              ["Y Offset (mm)", "0", "number"],
              ["Rotation", "0", "number"],
            ],
          },
        ],
      },
    ],
    actions: ["OK", "Cancel", "Apply"],
    variants: ["Rotation appears for Corner Mullions only."],
    sourceLabel: "properties.rs:3484",
    url: "https://github.com/acpvarchitects/BIMCraft/blob/43d993d48737bea4ae95c88ba87caec9ffdd2ff5/crates/ui-egui/src/properties.rs#L3484",
    revisionLabel: "Family Editor fork · 43d993d48",
  },
  {
    id: "type-properties-rooms",
    sourceId: "type-properties",
    title: "Type Properties",
    context: "System Family · Rooms",
    group: "Model types",
    source: "properties.rs:3484",
    layout: "form",
    summary:
      "Keep the active type and its duplication action above the settings that apply to every element of that type.",
    pages: [
      {
        name: "Overview",
        sections: [
          {
            title: "Type",
            fields: [
              ["Family", "Rooms", "read"],
              ["Type", "Standard", "select", "Standard"],
            ],
          },
          {
            title: "Type actions",
            columns: ["Action"],
            rows: [],
            tools: ["Duplicate…", "Rename…"],
            selectable: false,
          },
          {
            title: "Floor and Ceiling",
            fields: [
              ["Floor", "None", "select", "None|Generic - 150mm"],
              ["Ceiling", "Tile 600 x 600", "select", "None|Tile 600 x 600"],
              ["Ceiling Height (mm)", "2600", "number"],
            ],
          },
          {
            title: "Graphics",
            fields: [
              ["Colour on plans", false, "check"],
              ["Colour", "#B6B2AD", "color"],
            ],
          },
        ],
      },
    ],
    actions: ["OK", "Cancel", "Apply"],
    variants: [
      "Floor Offset and Ceiling Height appear only when a corresponding finish type is set.",
    ],
    sourceLabel: "properties.rs:3484",
    url: "https://github.com/acpvarchitects/BIMCraft/blob/43d993d48737bea4ae95c88ba87caec9ffdd2ff5/crates/ui-egui/src/properties.rs#L3484",
    revisionLabel: "Family Editor fork · 43d993d48",
  },
  {
    id: "family-instance-type-properties",
    sourceId: "family-type-properties",
    title: "Type Properties",
    context: "Project · Loaded family type",
    group: "Model types",
    source: "properties.rs:4074",
    layout: "form",
    summary:
      "Distinguish values shared by all instances of the chosen type from calculated values. Keep type duplication separate from parameter edits.",
    pages: [
      {
        name: "Overview",
        sections: [
          {
            title: "Type",
            fields: [
              ["Family", "Cabinet", "read"],
              ["Type", "A", "select", "A"],
            ],
          },
          {
            title: "Type actions",
            columns: ["Action"],
            rows: [],
            tools: ["Duplicate…", "Rename…"],
            selectable: false,
          },
          {
            title: "Dimensions",
            fields: [
              ["Width (mm)", "1000", "number"],
              ["Height", "500 mm", "read"],
              ["Depth (mm)", "600", "number"],
            ],
          },
          {
            title: "Visibility",
            fields: [["Show Top", true, "check"]],
          },
        ],
      },
    ],
    actions: ["OK", "Cancel", "Apply"],
    variants: [
      "Defined family parameters are grouped by their native parameter group. Formula values are read-only; family-type, material and Yes/No values use appropriate field types. This is distinct from Family Types in the Family Editor.",
    ],
    sourceLabel: "properties.rs:4074",
    url: "https://github.com/acpvarchitects/BIMCraft/blob/43d993d48737bea4ae95c88ba87caec9ffdd2ff5/crates/ui-egui/src/properties.rs#L4074",
    revisionLabel: "Family Editor fork · 43d993d48",
  },
  {
    id: "building-codes",
    sourceId: "building-codes-dialog",
    title: "Building Codes",
    context: "Manage · Project building rules",
    group: "Project settings",
    source: "codes.rs:1653",
    layout: "navigator",
    summary:
      "Keep disciplines, selected rules and the origin of their values separate. Show which rule is taken from the code and which is a local change.",
    pages: [
      {
        name: "Overview",
        sections: [
          {
            title: "Region preset",
            fields: [
              [
                "Region preset",
                "Project default",
                "select",
                "Project default|Custom",
              ],
            ],
          },
          {
            title: "Disciplines",
            columns: ["Discipline", "Selected code", "Status"],
            rows: [
              ["Architectural", "Project default", "not checked yet"],
              ["Structural", "Project default", "not checked yet"],
              ["Electrical", "Project default", "not checked yet"],
              ["Mechanical", "Project default", "not checked yet"],
              ["Plumbing", "Project default", "not checked yet"],
            ],
            tools: ["Import All…", "Export All…"],
            selectable: true,
          },
          {
            title: "Site and Climate",
            fields: [["Altitude", "0", "number"]],
          },
        ],
      },
      {
        name: "Architectural",
        sections: [
          {
            title: "Code",
            fields: [
              ["Code", "Project default", "select", "Project default|Custom"],
            ],
          },
          {
            title: "Code Sections",
            options: ["Stairs"],
            selected: 0,
            multiple: false,
          },
          {
            title: "Stairs",
            columns: ["Rule", "Value", "From", "Source"],
            rows: [["Headroom", "Use selected code", "Code", "Selected code"]],
            tools: ["Import…", "Export…", "Save Code"],
            selectable: true,
          },
        ],
      },
      {
        name: "Structural",
        sections: [
          {
            title: "Code",
            fields: [
              ["Code", "Project default", "select", "Project default|Custom"],
            ],
          },
          {
            title: "Code Sections",
            options: ["Loads"],
            selected: 0,
            multiple: false,
          },
          {
            title: "Loads",
            columns: ["Rule", "Value", "From", "Source"],
            rows: [
              ["Floor live load", "Use selected code", "Code", "Selected code"],
            ],
            tools: ["Import…", "Export…", "Save Code"],
            selectable: true,
          },
        ],
      },
      {
        name: "Electrical",
        sections: [
          {
            title: "Code",
            fields: [
              ["Code", "Project default", "select", "Project default|Custom"],
            ],
          },
          {
            title: "Code Sections",
            options: ["Electrical Settings"],
            selected: 0,
            multiple: false,
          },
          {
            title: "Electrical Settings",
            columns: ["Rule", "Value", "From", "Source"],
            rows: [["Voltage", "Use selected code", "Code", "Selected code"]],
            tools: ["Import…", "Export…", "Save Code"],
            selectable: true,
          },
        ],
      },
      {
        name: "Mechanical",
        sections: [
          {
            title: "Code",
            fields: [
              ["Code", "Project default", "select", "Project default|Custom"],
            ],
          },
          {
            title: "Code Sections",
            options: ["Ventilation"],
            selected: 0,
            multiple: false,
          },
          {
            title: "Ventilation",
            columns: ["Rule", "Value", "From", "Source"],
            rows: [
              ["Air changes", "Use selected code", "Code", "Selected code"],
            ],
            tools: ["Import…", "Export…", "Save Code"],
            selectable: true,
          },
        ],
      },
      {
        name: "Plumbing",
        sections: [
          {
            title: "Code",
            fields: [
              ["Code", "Project default", "select", "Project default|Custom"],
            ],
          },
          {
            title: "Code Sections",
            options: ["Water Supply"],
            selected: 0,
            multiple: false,
          },
          {
            title: "Water Supply",
            columns: ["Rule", "Value", "From", "Source"],
            rows: [
              [
                "Water supply pressure",
                "Use selected code",
                "Code",
                "Selected code",
              ],
            ],
            tools: ["Import…", "Export…", "Save Code"],
            selectable: true,
          },
        ],
      },
    ],
    actions: ["OK", "Cancel", "Apply"],
    variants: [
      "Discipline pages show applicable code sections, a rule source, local overrides, and amendments. Electrical includes electrical project settings.",
    ],
    sourceLabel: "codes.rs:1653",
    url: "https://github.com/acpvarchitects/BIMCraft/blob/43d993d48737bea4ae95c88ba87caec9ffdd2ff5/crates/ui-egui/src/codes.rs#L1653",
    revisionLabel: "Family Editor fork · 43d993d48",
  },
  {
    id: "stair-code-findings",
    sourceId: "stair-code-findings",
    title: "Building Code Check",
    context: "Selected stair · Headroom finding",
    group: "Project settings",
    source: "codes.rs:1508",
    layout: "report",
    summary:
      "Place element-specific findings before suggested changes. Keep each alternative’s remaining rule failures visible beside its Apply action.",
    pages: [
      {
        name: "Overview",
        sections: [
          {
            title: "Stair findings",
            columns: ["Rule", "Finding"],
            rows: [["Headroom", "The headroom is too low."]],
            tools: [],
            selectable: false,
          },
          {
            title: "Stairs that fit the rules, the nearest first",
            columns: ["Proposal", "Changes"],
            rows: [["1", "Adjust the stair to clear the headroom finding."]],
            tools: ["Apply 1"],
            selectable: true,
          },
        ],
      },
    ],
    actions: ["Cut Opening", "Building Codes…", "Close"],
    variants: [
      "Cut Opening is offered only for a low-headroom finding. If no proposal fits every rule, the editor shows the closest options and their remaining failures.",
    ],
    sourceLabel: "codes.rs:1508",
    url: "https://github.com/acpvarchitects/BIMCraft/blob/43d993d48737bea4ae95c88ba87caec9ffdd2ff5/crates/ui-egui/src/codes.rs#L1508",
    revisionLabel: "Family Editor fork · 43d993d48",
  },
  {
    id: "assign-view-template",
    sourceId: "view-templates",
    title: "Assign View Template",
    context: "Floor plan · Level 1",
    group: "Project settings",
    source: "templates.rs:306",
    layout: "navigator",
    summary:
      "Show the compatible templates beside the groups each controls, and keep <None> selectable to remove the assignment.",
    pages: [
      {
        name: "Overview",
        sections: [
          {
            title: "Templates",
            options: ["<None>", "Architectural Plan", "Presentation Plan"],
            selected: 0,
            multiple: false,
          },
          {
            title: "Settings",
            columns: ["Parameter", "Value", "Include"],
            rows: [
              ["Scale", "1:100", "Yes"],
              ["View Range", "Edit…", "Yes"],
              ["Detail Level", "Fine", "Yes"],
              ["Visibility/Graphics Overrides", "Edit…", "Yes"],
            ],
            tools: [],
            selectable: true,
          },
        ],
      },
    ],
    actions: ["OK", "Cancel", "Apply"],
    sourceLabel: "templates.rs:306",
    url: "https://github.com/acpvarchitects/BIMCraft/blob/43d993d48737bea4ae95c88ba87caec9ffdd2ff5/crates/ui-egui/src/templates.rs#L306",
    revisionLabel: "Family Editor fork · 43d993d48",
  },
  {
    id: "type-properties-curtain-wall",
    sourceId: "type-properties",
    title: "Type Properties",
    context: "System Family · Curtain Wall",
    group: "Model types",
    source: "properties.rs:3484",
    layout: "form",
    summary:
      "Keep curtain system layout beside its read-only thickness. Edit… opens the grid pattern editor.",
    pages: [
      {
        name: "Overview",
        sections: [
          {
            title: "Type",
            fields: [
              ["Family", "Walls", "read"],
              ["Type", "Curtain Wall", "select", "Curtain Wall"],
            ],
          },
          {
            title: "Construction",
            fields: [["Thickness", "50 mm", "read"]],
          },
          {
            title: "Layout",
            columns: ["Action"],
            rows: [],
            tools: ["Edit…", "Duplicate…", "Rename…"],
            selectable: false,
          },
        ],
      },
    ],
    actions: ["OK", "Cancel", "Apply"],
    sourceLabel: "properties.rs:3484",
    url: "https://github.com/acpvarchitects/BIMCraft/blob/43d993d48737bea4ae95c88ba87caec9ffdd2ff5/crates/ui-egui/src/properties.rs#L3484",
    revisionLabel: "Family Editor fork · 43d993d48",
  },
  {
    id: "materials-upstream",
    sourceId: "materials",
    title: "Materials",
    context: "Pinned upstream · Appearance and material parameters",
    group: "Graphics and annotation",
    source: "materials.rs:1033",
    layout: "navigator",
    summary:
      "Keep the project library, appearance editor and material parameters in separate areas. Preserve the cube preview when comparing fill, shade, and texture settings.",
    pages: [
      {
        name: "Appearance",
        sections: [
          {
            title: "Material library",
            fields: [
              ["Search materials", "", "text"],
              ["Favorites only", false, "check"],
            ],
          },
          {
            title: "Project materials",
            options: [
              "Brick",
              "Ceramic tile",
              "Concrete",
              "Concrete block",
              "Copper",
              "Fabric",
              "Glass",
              "Gypsum board",
              "Insulation",
              "Membrane",
              "Metal",
              "Plaster",
              "Porcelain",
              "PVC",
              "Roof tiles",
              "Screed",
              "Timber",
            ],
            selected: 0,
            multiple: false,
          },
          {
            title: "Library actions",
            columns: ["Action"],
            rows: [],
            tools: ["New", "Duplicate", "Delete"],
            selectable: false,
          },
          {
            title: "Identity",
            fields: [["Name", "Brick", "text"]],
          },
          {
            title: "Shading",
            fields: [
              ["Color", "#B25C46", "color"],
              ["Transparency (%)", "0", "number"],
            ],
          },
          {
            title: "Surface Pattern",
            fields: [
              ["Fill", "Pattern", "select", "Pattern|Image"],
              [
                "Foreground Pattern",
                "Brick",
                "select",
                "None|Brick|Diagonal|Concrete|Solid Fill",
              ],
              ["Foreground Color", "#B25C46", "color"],
              [
                "Background Pattern",
                "None",
                "select",
                "None|Brick|Diagonal|Solid Fill",
              ],
              ["Background Color", "#FFFFFF", "color"],
            ],
          },
          {
            title: "Cut Pattern",
            fields: [
              ["Fill", "Pattern", "select", "Pattern|Image"],
              [
                "Foreground Pattern",
                "Brick",
                "select",
                "None|Brick|Diagonal|Concrete|Solid Fill",
              ],
              ["Foreground Color", "#B25C46", "color"],
              [
                "Background Pattern",
                "None",
                "select",
                "None|Brick|Diagonal|Solid Fill",
              ],
              ["Background Color", "#FFFFFF", "color"],
            ],
          },
          {
            title: "Texture",
            fields: [
              [
                "Texture",
                "Brick",
                "select",
                "None|Brick|Block|Boards|Concrete|Plaster|Picture",
              ],
              ["Tile Width", "900", "number"],
              ["Tile Height", "600", "number"],
              ["Texture Angle", "0", "number"],
              ["Texture Offset Across", "0", "number"],
              ["Texture Offset Up", "0", "number"],
            ],
          },
          {
            title: "Appearance actions",
            columns: ["Action"],
            rows: [],
            tools: ["Standard Color…", "Load Image…"],
            selectable: false,
          },
        ],
      },
      {
        name: "Parameters",
        sections: [
          {
            title: "Identity Data",
            fields: [
              ["Mark", "", "text"],
              ["Description", "", "text"],
              ["Class", "", "text"],
              ["Keywords", "", "text"],
              ["Comments", "", "text"],
            ],
          },
          {
            title: "Product Information",
            fields: [
              ["Manufacturer", "", "text"],
              ["Model", "", "text"],
              ["Cost", "0", "number"],
              ["URL", "", "text"],
            ],
          },
          {
            title: "Project Parameters",
            columns: ["Name", "Value"],
            rows: [],
            tools: ["Add Parameter"],
            selectable: false,
          },
        ],
      },
    ],
    actions: ["Favorites…", "Close"],
    revision: "upstream",
    preview: "brick",
    variants: [
      "New can create a Custom material or use a standard color.",
      "Surface and cut can use an embedded image fill instead of foreground/background linework.",
      "When opened from the Family Editor, the dialog changes the project’s materials.",
    ],
    native: "materials-brick",
    sourceLabel: "materials.rs:1033",
    url: "https://github.com/IPedrax/BIMCraft/blob/f902289cc037272254b51b834d9f81f97192520b/crates/ui-egui/src/materials.rs#L1033",
    revisionLabel: "Upstream main · f902289cc",
  },
  {
    id: "family-types",
    sourceId: "family-dialog",
    title: "Family Types",
    context: "Cabinet · Type A",
    group: "Family Editor",
    source: "editor/document.rs:2508",
    layout: "table",
    summary:
      "Keep the chosen type and type actions above the grouped parameter table. Place the dimensioned Cabinet preview at the right and highlight the selected dimension.",
    pages: [
      {
        name: "Overview",
        sections: [
          {
            title: "Family type",
            fields: [
              ["Type name", "A", "select", "A|B"],
              ["Search parameters", "", "text"],
            ],
          },
          {
            title: "Type actions",
            columns: ["Type"],
            rows: [["A"]],
            tools: ["New Type", "Rename Type", "Delete Type"],
          },
          {
            title: "Dimensions",
            columns: ["Parameter", "Value", "Formula", "Lock"],
            rows: [
              ["Width", "1000 mm", "", ""],
              ["Height", "500 mm", "Width / 2", ""],
              ["Depth", "600 mm", "", ""],
            ],
            tools: [
              "New Parameter",
              "Edit Parameter",
              "Delete Parameter",
              "Move Up",
              "Move Down",
              "Ascending",
              "Descending",
            ],
            selectable: true,
          },
          {
            title: "Visibility",
            columns: ["Parameter", "Value", "Formula", "Lock"],
            rows: [["Show Top", "Yes", "", ""]],
            selectable: true,
          },
          {
            title: "Other",
            columns: ["Parameter", "Value", "Formula", "Lock"],
            rows: [["Note (default)", "dry", "", ""]],
            selectable: true,
          },
        ],
      },
    ],
    actions: ["Apply", "Cancel", "OK"],
    preview: "cabinet",
    variants: [
      "Type B sets Width to 600 mm and evaluates Height to 300 mm. Formula-driven values are read-only.",
      "Door or window families require length parameters Width and Height. Formulas can also read Wall Thickness.",
      "Lock is available on a dimension label when a formula or reporting dimension does not drive it.",
    ],
    native: "family-types",
    sourceLabel: "editor/document.rs:2508",
    url: "https://github.com/acpvarchitects/BIMCraft/blob/43d993d48737bea4ae95c88ba87caec9ffdd2ff5/crates/ui-egui/src/editor/document.rs#L2508",
    revisionLabel: "Family Editor fork · 43d993d48",
  },
  {
    id: "family-category-parameters",
    sourceId: "family-dialog",
    title: "Family Category and Parameters",
    context: "Cabinet · Generic",
    group: "Family Editor",
    source: "editor/document.rs:2508",
    layout: "form",
    summary:
      "Keep the category filter and selection together. Align editable family options in a second section so the selected category stays visible while settings are reviewed.",
    pages: [
      {
        name: "Overview",
        sections: [
          {
            title: "Family",
            fields: [
              ["Family name", "Cabinet", "text"],
              ["Filter", "", "text"],
            ],
          },
          {
            title: "Family Category",
            options: [
              "Furniture",
              "Casework",
              "Plumbing Fixtures",
              "Drains",
              "Pipe Fittings",
              "Pipe Accessories",
              "Electrical Equipment",
              "Outlets",
              "Switches",
              "Air Terminals",
              "Earthing Electrodes",
              "Inspection Boxes",
              "Data Outlets",
              "Voice Outlets",
              "Patch Panels",
              "Racks",
              "Lighting",
              "Generic",
              "Door",
              "Window",
            ],
            selected: 17,
            multiple: false,
          },
          {
            title: "Family Parameters",
            fields: [
              ["Work Plane-Based", false, "check"],
              ["Always Vertical", true, "check"],
              ["Cut with Voids When Loaded", false, "check"],
              ["Shared", false, "check"],
              ["Room Calculation Point", false, "check"],
              ["Enable Cutting in Views", true, "check"],
              ["By Category", true, "check"],
              ["OmniClass Number", "", "text"],
              ["OmniClass Title", "", "text"],
              ["Default Elevation", "0 mm", "number"],
            ],
          },
        ],
      },
    ],
    actions: ["Apply", "Cancel", "OK"],
    variants: [
      "Enabling Room Calculation Point reveals X, Y and Z at 0, 0 and 300 mm.",
      "By Category controls whether Enable Cutting in Views is inherited or editable.",
    ],
    sourceLabel: "editor/document.rs:2508",
    url: "https://github.com/acpvarchitects/BIMCraft/blob/43d993d48737bea4ae95c88ba87caec9ffdd2ff5/crates/ui-egui/src/editor/document.rs#L2508",
    revisionLabel: "Family Editor fork · 43d993d48",
  },
  {
    id: "family-category-parameters-hosted",
    sourceId: "family-dialog",
    title: "Family Category and Parameters",
    context: "Single Door · Door",
    group: "Family Editor",
    source: "editor/document.rs:2508",
    layout: "form",
    summary:
      "Keep the category filter and selection together. Align editable family options in a second section so the selected category stays visible while settings are reviewed.",
    pages: [
      {
        name: "Overview",
        sections: [
          {
            title: "Family",
            fields: [
              ["Family name", "Single Door", "text"],
              ["Filter", "", "text"],
            ],
          },
          {
            title: "Family Category",
            options: [
              "Furniture",
              "Casework",
              "Plumbing Fixtures",
              "Drains",
              "Pipe Fittings",
              "Pipe Accessories",
              "Electrical Equipment",
              "Outlets",
              "Switches",
              "Air Terminals",
              "Earthing Electrodes",
              "Inspection Boxes",
              "Data Outlets",
              "Voice Outlets",
              "Patch Panels",
              "Racks",
              "Lighting",
              "Generic",
              "Door",
              "Window",
            ],
            selected: 18,
            multiple: false,
          },
          {
            title: "Family Parameters",
            fields: [
              [
                "Work Plane-Based",
                "Unavailable for a wall-hosted family",
                "read",
              ],
              ["Always Vertical", true, "check"],
              ["Cut with Voids When Loaded", false, "check"],
              ["Shared", false, "check"],
              ["Room Calculation Point", false, "check"],
              ["Enable Cutting in Views", true, "check"],
              ["By Category", true, "check"],
              ["OmniClass Number", "", "text"],
              ["OmniClass Title", "", "text"],
              ["Default Elevation", "0 mm", "number"],
              [
                "Operation",
                "Swing",
                "select",
                "(none)|Swing|Double Swing|Sliding|Double Sliding|Folding|Fixed|Sectional|Roller",
              ],
            ],
          },
        ],
      },
    ],
    actions: ["Apply", "Cancel", "OK"],
    variants: [
      "Window uses the same form and filters out door-only industrial operations.",
      "If Room Calculation Point is enabled, the X, Y and Z fields appear and default to 0, 0 and 300 mm.",
    ],
    sourceLabel: "editor/document.rs:2508",
    url: "https://github.com/acpvarchitects/BIMCraft/blob/43d993d48737bea4ae95c88ba87caec9ffdd2ff5/crates/ui-egui/src/editor/document.rs#L2508",
    revisionLabel: "Family Editor fork · 43d993d48",
  },
  {
    id: "new-family",
    sourceId: "new-family",
    title: "New Family",
    context: "File › New › Family",
    group: "Family Editor",
    source: "editor.rs:1472",
    layout: "navigator",
    summary:
      "Use a single column for the genuine categories and highlight the default Generic entry. A double-click opens the same selection as OK.",
    pages: [
      {
        name: "Overview",
        sections: [
          {
            title: "Category",
            options: [
              "Furniture",
              "Casework",
              "Plumbing Fixtures",
              "Drains",
              "Pipe Fittings",
              "Pipe Accessories",
              "Electrical Equipment",
              "Outlets",
              "Switches",
              "Air Terminals",
              "Earthing Electrodes",
              "Inspection Boxes",
              "Data Outlets",
              "Voice Outlets",
              "Patch Panels",
              "Racks",
              "Lighting",
              "Generic",
              "Door",
              "Window",
            ],
            selected: 17,
            multiple: false,
          },
        ],
      },
    ],
    actions: ["OK", "Cancel"],
    sourceLabel: "editor.rs:1472",
    url: "https://github.com/acpvarchitects/BIMCraft/blob/43d993d48737bea4ae95c88ba87caec9ffdd2ff5/crates/ui-egui/src/editor.rs#L1472",
    revisionLabel: "Family Editor fork · 43d993d48",
  },
  {
    id: "family-type-new-name",
    sourceId: "family-type-name",
    title: "Name",
    context: "Family Types › New Type",
    group: "Family Editor",
    source: "editor/types_dialog.rs:512",
    layout: "prompt",
    summary:
      "Keep the single editable value and its validation together. The name must be unique within the family.",
    pages: [
      {
        name: "Overview",
        sections: [
          {
            title: "New Type",
            fields: [["Name", "A 2", "text"]],
          },
        ],
      },
    ],
    actions: ["OK", "Cancel"],
    sourceLabel: "editor/types_dialog.rs:512",
    url: "https://github.com/acpvarchitects/BIMCraft/blob/43d993d48737bea4ae95c88ba87caec9ffdd2ff5/crates/ui-egui/src/editor/types_dialog.rs#L512",
    revisionLabel: "Family Editor fork · 43d993d48",
  },
  {
    id: "family-type-rename-name",
    sourceId: "family-type-name",
    title: "Name",
    context: "Family Types › Rename Type",
    group: "Family Editor",
    source: "editor/types_dialog.rs:512",
    layout: "prompt",
    summary:
      "Keep the single editable value and its validation together. The name must be unique within the family.",
    pages: [
      {
        name: "Overview",
        sections: [
          {
            title: "Rename Type",
            fields: [["Name", "A", "text"]],
          },
        ],
      },
    ],
    actions: ["OK", "Cancel"],
    sourceLabel: "editor/types_dialog.rs:512",
    url: "https://github.com/acpvarchitects/BIMCraft/blob/43d993d48737bea4ae95c88ba87caec9ffdd2ff5/crates/ui-egui/src/editor/types_dialog.rs#L512",
    revisionLabel: "Family Editor fork · 43d993d48",
  },
  {
    id: "family-parameter-properties",
    sourceId: "family-parameter-properties",
    title: "Parameter Properties",
    context: "Family Types › New or Edit Parameter",
    group: "Family Editor",
    source: "editor/types_dialog.rs:569",
    layout: "form",
    summary:
      "Keep parameter ownership above the definition. Align scope and reporting with the data type and keep standard and custom headings together.",
    pages: [
      {
        name: "Overview",
        sections: [
          {
            title: "Parameter source",
            options: ["Family parameter", "Shared parameter"],
            selected: 0,
            multiple: false,
          },
          {
            title: "Parameter Properties",
            fields: [
              ["Name", "Width", "text"],
              ["Scope", "Type", "select", "Type|Instance"],
              ["Reporting Parameter", false, "check"],
              [
                "Type of Parameter",
                "Length",
                "select",
                "Length|Number|Integer|Angle|Area|Volume|Yes/No|Text|URL|Material|Family Type",
              ],
              [
                "Group parameter under",
                "Dimensions",
                "select",
                "Constraints|Construction|Graphics|Materials and Finishes|Dimensions|Identity Data|Text|Visibility|Electrical|Mechanical|Plumbing|Structural|Data|Other",
              ],
              ["Or a heading of its own", "", "text"],
            ],
          },
        ],
      },
    ],
    actions: ["OK", "Cancel"],
    variants: [
      "New Parameter starts with a blank name. Edit Parameter opens the selected definition.",
      "Reporting is available for Length and Angle. Text and other data types cannot report a dimension.",
    ],
    sourceLabel: "editor/types_dialog.rs:569",
    url: "https://github.com/acpvarchitects/BIMCraft/blob/43d993d48737bea4ae95c88ba87caec9ffdd2ff5/crates/ui-egui/src/editor/types_dialog.rs#L569",
    revisionLabel: "Family Editor fork · 43d993d48",
  },
  {
    id: "family-shared-parameter-properties",
    sourceId: "family-parameter-properties",
    title: "Parameter Properties",
    context: "Family Types › Shared parameter",
    group: "Family Editor",
    source: "editor/types_dialog.rs:569",
    layout: "form",
    summary:
      "Show the shared definition file and chooser together. The selected entry supplies the read-only name and data type.",
    pages: [
      {
        name: "Overview",
        sections: [
          {
            title: "Parameter source",
            options: ["Family parameter", "Shared parameter"],
            selected: 1,
            multiple: false,
          },
          {
            title: "Shared parameter",
            fields: [
              ["Shared parameters file", "Cabinet-parameters.txt", "text"],
              [
                "Parameter",
                "Module Width",
                "select",
                "Module Width|Shelf Height",
              ],
            ],
          },
          {
            title: "Parameter Properties",
            fields: [
              ["Name", "Module Width", "read"],
              ["Scope", "Type", "select", "Type|Instance"],
              ["Reporting Parameter", false, "check"],
              ["Type of Parameter", "Length", "read"],
              [
                "Group parameter under",
                "Dimensions",
                "select",
                "Constraints|Construction|Graphics|Materials and Finishes|Dimensions|Identity Data|Text|Visibility|Electrical|Mechanical|Plumbing|Structural|Data|Other",
              ],
              ["Or a heading of its own", "", "text"],
            ],
          },
        ],
      },
    ],
    actions: ["OK", "Cancel"],
    variants: [
      "If the file cannot be read, the explanation appears beside the path and definition chooser.",
    ],
    sourceLabel: "editor/types_dialog.rs:569",
    url: "https://github.com/acpvarchitects/BIMCraft/blob/43d993d48737bea4ae95c88ba87caec9ffdd2ff5/crates/ui-egui/src/editor/types_dialog.rs#L569",
    revisionLabel: "Family Editor fork · 43d993d48",
  },
  {
    id: "family-type-parameter-properties",
    sourceId: "family-parameter-properties",
    title: "Parameter Properties",
    context: "Family Types › Family Type parameter",
    group: "Family Editor",
    source: "editor/types_dialog.rs:569",
    layout: "form",
    summary:
      "Place the category selector directly under Type of Parameter. Show the named source guidance where a matching nested family has yet to be loaded.",
    pages: [
      {
        name: "Overview",
        sections: [
          {
            title: "Parameter source",
            options: ["Family parameter", "Shared parameter"],
            selected: 0,
            multiple: false,
          },
          {
            title: "Parameter Properties",
            fields: [
              ["Name", "Handle Type", "text"],
              ["Scope", "Type", "select", "Type|Instance"],
              [
                "Type of Parameter",
                "Family Type",
                "select",
                "Length|Number|Integer|Angle|Area|Volume|Yes/No|Text|URL|Material|Family Type",
              ],
              [
                "Category",
                "Furniture",
                "select",
                "Furniture|Casework|Plumbing Fixtures|Drains|Pipe Fittings|Pipe Accessories|Electrical Equipment|Outlets|Switches|Air Terminals|Earthing Electrodes|Inspection Boxes|Data Outlets|Voice Outlets|Patch Panels|Racks|Lighting|Generic|Door|Window",
              ],
              [
                "Group parameter under",
                "Other",
                "select",
                "Constraints|Construction|Graphics|Materials and Finishes|Dimensions|Identity Data|Text|Visibility|Electrical|Mechanical|Plumbing|Structural|Data|Other",
              ],
              ["Or a heading of its own", "", "text"],
            ],
          },
          {
            title: "Nested families",
            text: "No family of this category is loaded into this family yet: Insert > Load Family.",
          },
        ],
      },
    ],
    actions: ["OK", "Cancel"],
    sourceLabel: "editor/types_dialog.rs:569",
    url: "https://github.com/acpvarchitects/BIMCraft/blob/43d993d48737bea4ae95c88ba87caec9ffdd2ff5/crates/ui-egui/src/editor/types_dialog.rs#L569",
    revisionLabel: "Family Editor fork · 43d993d48",
  },
  {
    id: "associate-family-parameter",
    sourceId: "associate-family-parameter",
    title: "Associate Family Parameter",
    context: "Extrusion › Material association",
    group: "Family Editor",
    source: "adaptive_editor.rs:717",
    layout: "navigator",
    summary:
      "Keep the selected property and parameter type above compatible candidates. Offer <None> in the same list where a user can disconnect an association.",
    pages: [
      {
        name: "Overview",
        sections: [
          {
            title: "Association",
            fields: [
              ["Family parameter", "Material", "read"],
              ["Parameter type", "Material", "read"],
            ],
          },
          {
            title: "Existing family parameters of compatible type",
            options: ["<None>", "Panel Material"],
            selected: 1,
            multiple: false,
          },
          {
            title: "Parameter actions",
            columns: ["Parameter"],
            rows: [],
            tools: ["New Parameter"],
          },
        ],
      },
    ],
    actions: ["OK", "Cancel"],
    sourceLabel: "adaptive_editor.rs:717",
    url: "https://github.com/acpvarchitects/BIMCraft/blob/43d993d48737bea4ae95c88ba87caec9ffdd2ff5/crates/ui-egui/src/adaptive_editor.rs#L717",
    revisionLabel: "Family Editor fork · 43d993d48",
  },
  {
    id: "associated-new-parameter-properties",
    sourceId: "associate-family-parameter",
    title: "Parameter Properties",
    context: "Associate Family Parameter › New Parameter",
    group: "Family Editor",
    source: "adaptive_editor.rs:717",
    layout: "form",
    summary:
      "Keep the compatible Parameter Type fixed. Limit edits to the new name and scope before returning to the association picker.",
    pages: [
      {
        name: "Overview",
        sections: [
          {
            title: "Parameter",
            fields: [
              ["Name", "Panel Material", "text"],
              ["Scope", "Type", "select", "Type|Instance"],
              ["Type of Parameter", "Material", "read"],
            ],
          },
        ],
      },
    ],
    actions: ["OK", "Cancel"],
    sourceLabel: "adaptive_editor.rs:717",
    url: "https://github.com/acpvarchitects/BIMCraft/blob/43d993d48737bea4ae95c88ba87caec9ffdd2ff5/crates/ui-egui/src/adaptive_editor.rs#L717",
    revisionLabel: "Family Editor fork · 43d993d48",
  },
  {
    id: "family-view-range",
    sourceId: "family-view-range",
    title: "View Range",
    context: "Family Floor Plan › Ref. Level",
    group: "Family Editor",
    source: "editor/view_graphics.rs:340",
    layout: "form",
    summary:
      "Align the four offsets in one column. A blank Top uses Unlimited and the help line keeps the reference level explicit.",
    pages: [
      {
        name: "Overview",
        sections: [
          {
            title: "View Range",
            fields: [
              ["Top", "", "text"],
              ["Cut Plane", "1200 mm", "number"],
              ["Bottom", "0 mm", "number"],
              ["View Depth", "0 mm", "number"],
            ],
          },
          {
            title: "Reference",
            text: "Offsets from Ref. Level.",
          },
        ],
      },
    ],
    actions: ["OK", "Cancel"],
    variants: [
      "The dialog is offered for the family floor plan. The family ceiling plan uses its own cut and does not keep these settings.",
    ],
    sourceLabel: "editor/view_graphics.rs:340",
    url: "https://github.com/acpvarchitects/BIMCraft/blob/43d993d48737bea4ae95c88ba87caec9ffdd2ff5/crates/ui-egui/src/editor/view_graphics.rs#L340",
    revisionLabel: "Family Editor fork · 43d993d48",
  },
  {
    id: "family-element-graphics",
    sourceId: "family-element-graphics",
    title: "View-Specific Element Graphics",
    context: "Family plan · Selected extrusion",
    group: "Family Editor",
    source: "editor/view_graphics.rs:505",
    layout: "form",
    summary:
      "Use matching Projection and Cut controls so stroke and fill differences can be compared. Reset is grouped with the view-wide switches.",
    pages: [
      {
        name: "Overview",
        sections: [
          {
            title: "Projection",
            fields: [
              ["Override line color", true, "check"],
              ["Line color", "#282828", "color"],
              ["Override line weight", true, "check"],
              [
                "Line weight",
                "4 · 0.18 mm",
                "select",
                "0 · Hairline|1 · 0.10 mm|2 · 0.13 mm|3 · 0.15 mm|4 · 0.18 mm|5 · 0.20 mm|6 · 0.22 mm|7 · 0.25 mm|8 · 0.28 mm|9 · 0.30 mm|10 · 0.35 mm|11 · 0.40 mm|12 · 0.50 mm|13 · 0.70 mm|14 · 1.00 mm|15 · 1.40 mm|16 · 2.00 mm",
              ],
              ["Override line dash", true, "check"],
              ["Line dash", "Solid", "select", "Solid|Dashed|Dotted"],
              ["Override fill color", true, "check"],
              ["Fill color", "#C8C8C8", "color"],
            ],
          },
          {
            title: "Cut",
            fields: [
              ["Override line color", true, "check"],
              ["Line color", "#282828", "color"],
              ["Override line weight", true, "check"],
              [
                "Line weight",
                "10 · 0.35 mm",
                "select",
                "0 · Hairline|1 · 0.10 mm|2 · 0.13 mm|3 · 0.15 mm|4 · 0.18 mm|5 · 0.20 mm|6 · 0.22 mm|7 · 0.25 mm|8 · 0.28 mm|9 · 0.30 mm|10 · 0.35 mm|11 · 0.40 mm|12 · 0.50 mm|13 · 0.70 mm|14 · 1.00 mm|15 · 1.40 mm|16 · 2.00 mm",
              ],
              ["Override line dash", true, "check"],
              ["Line dash", "Solid", "select", "Solid|Dashed|Dotted"],
              ["Override fill color", true, "check"],
              ["Fill color", "#C8C8C8", "color"],
            ],
          },
          {
            title: "Display",
            fields: [["Halftone", false, "check"]],
          },
          {
            title: "Style actions",
            columns: ["Settings"],
            rows: [],
            tools: ["Reset"],
          },
        ],
      },
    ],
    actions: ["OK", "Cancel"],
    preview: "line",
    sourceLabel: "editor/view_graphics.rs:505",
    url: "https://github.com/acpvarchitects/BIMCraft/blob/43d993d48737bea4ae95c88ba87caec9ffdd2ff5/crates/ui-egui/src/editor/view_graphics.rs#L505",
    revisionLabel: "Family Editor fork · 43d993d48",
  },
  {
    id: "family-element-graphics-3d",
    sourceId: "family-element-graphics",
    title: "View-Specific Element Graphics",
    context: "Family {3D} · Selected extrusion",
    group: "Family Editor",
    source: "editor/view_graphics.rs:505",
    layout: "form",
    summary:
      "Use matching Projection and Cut controls so stroke and fill differences can be compared. Reset is grouped with the view-wide switches.",
    pages: [
      {
        name: "Overview",
        sections: [
          {
            title: "Projection",
            fields: [
              ["Override line color", true, "check"],
              ["Line color", "#282828", "color"],
              ["Override line weight", true, "check"],
              [
                "Line weight",
                "4 · 0.18 mm",
                "select",
                "0 · Hairline|1 · 0.10 mm|2 · 0.13 mm|3 · 0.15 mm|4 · 0.18 mm|5 · 0.20 mm|6 · 0.22 mm|7 · 0.25 mm|8 · 0.28 mm|9 · 0.30 mm|10 · 0.35 mm|11 · 0.40 mm|12 · 0.50 mm|13 · 0.70 mm|14 · 1.00 mm|15 · 1.40 mm|16 · 2.00 mm",
              ],
              ["Override line dash", true, "check"],
              ["Line dash", "Solid", "select", "Solid|Dashed|Dotted"],
              ["Override fill color", true, "check"],
              ["Fill color", "#C8C8C8", "color"],
            ],
          },
          {
            title: "Cut",
            fields: [
              ["Override line color", true, "check"],
              ["Line color", "#282828", "color"],
              ["Override line weight", true, "check"],
              [
                "Line weight",
                "10 · 0.35 mm",
                "select",
                "0 · Hairline|1 · 0.10 mm|2 · 0.13 mm|3 · 0.15 mm|4 · 0.18 mm|5 · 0.20 mm|6 · 0.22 mm|7 · 0.25 mm|8 · 0.28 mm|9 · 0.30 mm|10 · 0.35 mm|11 · 0.40 mm|12 · 0.50 mm|13 · 0.70 mm|14 · 1.00 mm|15 · 1.40 mm|16 · 2.00 mm",
              ],
              ["Override line dash", true, "check"],
              ["Line dash", "Solid", "select", "Solid|Dashed|Dotted"],
              ["Override fill color", true, "check"],
              ["Fill color", "#C8C8C8", "color"],
            ],
          },
          {
            title: "Display",
            fields: [
              ["Halftone", false, "check"],
              ["Transparency", "0%", "number"],
            ],
          },
          {
            title: "Style actions",
            columns: ["Settings"],
            rows: [],
            tools: ["Reset"],
          },
        ],
      },
    ],
    actions: ["OK", "Cancel"],
    preview: "line",
    sourceLabel: "editor/view_graphics.rs:505",
    url: "https://github.com/acpvarchitects/BIMCraft/blob/43d993d48737bea4ae95c88ba87caec9ffdd2ff5/crates/ui-egui/src/editor/view_graphics.rs#L505",
    revisionLabel: "Family Editor fork · 43d993d48",
  },
  {
    id: "family-purge-unused",
    sourceId: "family-purge",
    title: "Purge Unused",
    context: "Family Editor › Manage",
    group: "Family Editor",
    source: "editor/purge.rs:46",
    layout: "navigator",
    summary:
      "Group checked candidates by parameters and nested families. Keep the scope note beside the list so draft cleanup is clearly distinguished from project changes.",
    pages: [
      {
        name: "Overview",
        sections: [
          {
            title: "Unused items",
            text: "Tick what to take out of the family. Only what nothing in it uses is listed.",
          },
          {
            title: "Parameters",
            fields: [["Finish Note", true, "check"]],
          },
          {
            title: "Nested Families",
            fields: [["Sample Handle", true, "check"]],
          },
          {
            title: "Scope",
            text: "It goes from the family's draft; Load into Project takes it out of the project's.",
          },
        ],
      },
    ],
    actions: ["OK", "Cancel"],
    variants: ["Empty state: Nothing in the family is unused."],
    sourceLabel: "editor/purge.rs:46",
    url: "https://github.com/acpvarchitects/BIMCraft/blob/43d993d48737bea4ae95c88ba87caec9ffdd2ff5/crates/ui-egui/src/editor/purge.rs#L46",
    revisionLabel: "Family Editor fork · 43d993d48",
  },
  {
    id: "family-paste-selected-views",
    sourceId: "family-paste-views",
    title: "Paste Aligned to Selected Views",
    context: "Family Editor › Paste",
    group: "Family Editor",
    source: "editor/clipboard.rs:512",
    layout: "navigator",
    summary:
      "Put compatible destinations in a short checklist. Enable OK when at least one view is checked.",
    pages: [
      {
        name: "Overview",
        sections: [
          {
            title: "Paste aligned",
            text: "Paste the dimensions into these views:",
          },
          {
            title: "Views",
            fields: [
              ["Floor Plan: Ref. Level", true, "check"],
              ["Ceiling Plan: Ref. Level", false, "check"],
            ],
          },
        ],
      },
    ],
    actions: ["OK", "Cancel"],
    sourceLabel: "editor/clipboard.rs:512",
    url: "https://github.com/acpvarchitects/BIMCraft/blob/43d993d48737bea4ae95c88ba87caec9ffdd2ff5/crates/ui-egui/src/editor/clipboard.rs#L512",
    revisionLabel: "Family Editor fork · 43d993d48",
  },
  {
    id: "family-element-visibility",
    sourceId: "family-visibility",
    title: "Family Element Visibility Settings",
    context: "Extrusion or nested instance",
    group: "Family Editor",
    source: "editor/visibility.rs:73",
    layout: "form",
    summary:
      "Keep orientation in its own group and the three detail levels on the same row. Default restores the selected element kind’s initial settings.",
    pages: [
      {
        name: "Overview",
        sections: [
          {
            title: "View Specific Display",
            fields: [
              ["Plan/RCP", true, "check"],
              ["Front/Back", true, "check"],
              ["Left/Right", true, "check"],
              ["Only shown when cut", false, "check"],
            ],
          },
          {
            title: "Detail Levels",
            fields: [
              ["Coarse", true, "check"],
              ["Medium", true, "check"],
              ["Fine", true, "check"],
            ],
          },
          {
            title: "Model scope",
            text: "What a view leaves out stays in the model, its schedules and IFC.",
          },
        ],
      },
    ],
    actions: ["Default", "OK", "Cancel"],
    sourceLabel: "editor/visibility.rs:73",
    url: "https://github.com/acpvarchitects/BIMCraft/blob/43d993d48737bea4ae95c88ba87caec9ffdd2ff5/crates/ui-egui/src/editor/visibility.rs#L73",
    revisionLabel: "Family Editor fork · 43d993d48",
  },
  {
    id: "family-element-visibility-symbol",
    sourceId: "family-visibility",
    title: "Family Element Visibility Settings",
    context: "Symbolic line or annotation",
    group: "Family Editor",
    source: "editor/visibility.rs:73",
    layout: "form",
    summary:
      "Keep orientation in its own group and the three detail levels on the same row. Default restores the selected element kind’s initial settings.",
    pages: [
      {
        name: "Overview",
        sections: [
          {
            title: "View Specific Display",
            text: "A symbol is drawn only in plan: only its detail levels change",
          },
          {
            title: "Detail Levels",
            fields: [
              ["Coarse", true, "check"],
              ["Medium", true, "check"],
              ["Fine", true, "check"],
            ],
          },
          {
            title: "Model scope",
            text: "What a view leaves out stays in the model, its schedules and IFC.",
          },
        ],
      },
    ],
    actions: ["Default", "OK", "Cancel"],
    sourceLabel: "editor/visibility.rs:73",
    url: "https://github.com/acpvarchitects/BIMCraft/blob/43d993d48737bea4ae95c88ba87caec9ffdd2ff5/crates/ui-egui/src/editor/visibility.rs#L73",
    revisionLabel: "Family Editor fork · 43d993d48",
  },
  {
    id: "family-selection-filter",
    sourceId: "family-selection-filter",
    title: "Filter",
    context: "Family Editor › Mixed selection",
    group: "Family Editor",
    source: "editor/selection.rs:253",
    layout: "table",
    summary:
      "Keep kind checkboxes and right-aligned counts in one short table. Update the total when the selection is narrowed.",
    pages: [
      {
        name: "Overview",
        sections: [
          {
            title: "Current selection",
            columns: ["Category", "Count"],
            rows: [
              ["Extrusions", "1"],
              ["Reference Planes", "2"],
            ],
            tools: ["Check All", "Check None"],
            selectable: true,
          },
          {
            title: "Selection",
            text: "Total selected items: 3",
          },
        ],
      },
    ],
    actions: ["OK", "Cancel"],
    sourceLabel: "editor/selection.rs:253",
    url: "https://github.com/acpvarchitects/BIMCraft/blob/43d993d48737bea4ae95c88ba87caec9ffdd2ff5/crates/ui-egui/src/editor/selection.rs#L253",
    revisionLabel: "Family Editor fork · 43d993d48",
  },
  {
    id: "family-select-by-id",
    sourceId: "family-select-by-id",
    title: "Select by ID",
    context: "Family Editor › Selection",
    group: "Family Editor",
    source: "editor/selection.rs:282",
    layout: "form",
    summary:
      "Keep matching feedback immediately below the ID input. Make adding or replacing the selection explicit above the footer.",
    pages: [
      {
        name: "Overview",
        sections: [
          {
            title: "Selection",
            fields: [
              [
                "IDs, GUIDs or IFC GlobalIds, as many as you like",
                "100005, 100006",
                "area",
              ],
              ["Add to the selection", false, "check"],
            ],
          },
          {
            title: "Matches",
            text: "Finds 2.",
          },
        ],
      },
    ],
    actions: ["OK", "Cancel"],
    variants: [
      "OK is disabled until an item matches. Invalid tokens are named beside the matched count.",
    ],
    sourceLabel: "editor/selection.rs:282",
    url: "https://github.com/acpvarchitects/BIMCraft/blob/43d993d48737bea4ae95c88ba87caec9ffdd2ff5/crates/ui-egui/src/editor/selection.rs#L282",
    revisionLabel: "Family Editor fork · 43d993d48",
  },
  {
    id: "family-ids-of-selection",
    sourceId: "family-ids-of-selection",
    title: "IDs of Selection",
    context: "Family Editor › Selected forms",
    group: "Family Editor",
    source: "editor/selection.rs:326",
    layout: "report",
    summary:
      "Use a selectable Name, ID and GUID table. Keep the copy actions downstream of the current row count.",
    pages: [
      {
        name: "Overview",
        sections: [
          {
            title: "Selection",
            columns: ["Name", "ID", "GUID"],
            rows: [
              ["Extrusion", "100005", "00000000-0000-4000-8000-000000000001"],
              ["Reference Plane", "—", "—"],
            ],
            selectable: true,
          },
          {
            title: "Selection",
            text: "2 selected.",
          },
          {
            title: "Unsaved parts",
            text: "What was made since the family was opened has no ID yet: it is given one when the family is loaded into a project.",
          },
        ],
      },
    ],
    actions: ["Copy IDs", "Copy GUIDs", "Copy All", "Close"],
    sourceLabel: "editor/selection.rs:326",
    url: "https://github.com/acpvarchitects/BIMCraft/blob/43d993d48737bea4ae95c88ba87caec9ffdd2ff5/crates/ui-egui/src/editor/selection.rs#L326",
    revisionLabel: "Family Editor fork · 43d993d48",
  },
  {
    id: "family-work-plane",
    sourceId: "family-work-plane",
    title: "Work Plane",
    context: "Family Editor › Set work plane",
    group: "Family Editor",
    source: "editor/work_plane.rs:207",
    layout: "form",
    summary:
      "Show the current plane and its display switch above the replacement methods. Keep reference picking next to the named plane method.",
    pages: [
      {
        name: "Overview",
        sections: [
          {
            title: "Current Work Plane",
            fields: [
              ["Name", "Ref. Level", "read"],
              ["Show", false, "check"],
              ["Dissociate", "Unavailable", "read"],
            ],
          },
          {
            title: "Specify a new Work Plane",
            options: [
              "Name",
              "Pick a plane",
              "Pick a line and use the work plane it was sketched in",
            ],
            selected: 0,
            multiple: false,
          },
          {
            title: "Named plane",
            fields: [
              [
                "Name",
                "Ref. Level",
                "select",
                "Ref. Level|Center (Left/Right)|Center (Front/Back)",
              ],
            ],
          },
        ],
      },
    ],
    actions: ["OK", "Cancel"],
    variants: [
      "Pick a plane and Pick a line are available in a plan or elevation. A 3D view offers the named plane method.",
    ],
    sourceLabel: "editor/work_plane.rs:207",
    url: "https://github.com/acpvarchitects/BIMCraft/blob/43d993d48737bea4ae95c88ba87caec9ffdd2ff5/crates/ui-egui/src/editor/work_plane.rs#L207",
    revisionLabel: "Family Editor fork · 43d993d48",
  },
  {
    id: "family-edit-work-plane",
    sourceId: "family-work-plane",
    title: "Edit Work Plane",
    context: "Selected extrusion › Edit work plane",
    group: "Family Editor",
    source: "editor/work_plane.rs:207",
    layout: "form",
    summary:
      "Show the current plane and its display switch above the replacement methods. Keep reference picking next to the named plane method.",
    pages: [
      {
        name: "Overview",
        sections: [
          {
            title: "Current Work Plane",
            fields: [
              ["Name", "Ref. Level", "read"],
              ["Show", false, "check"],
              ["Dissociate", "Unavailable", "read"],
            ],
          },
          {
            title: "Specify a new Work Plane",
            options: [
              "Name",
              "Pick a plane",
              "Pick a line and use the work plane it was sketched in",
            ],
            selected: 0,
            multiple: false,
          },
          {
            title: "Named plane",
            fields: [
              [
                "Name",
                "Ref. Level",
                "select",
                "Ref. Level|Center (Left/Right)|Center (Front/Back)",
              ],
            ],
          },
        ],
      },
    ],
    actions: ["OK", "Cancel"],
    variants: [
      "Pick a plane and Pick a line are available in a plan or elevation. A 3D view offers the named plane method.",
    ],
    sourceLabel: "editor/work_plane.rs:207",
    url: "https://github.com/acpvarchitects/BIMCraft/blob/43d993d48737bea4ae95c88ba87caec9ffdd2ff5/crates/ui-egui/src/editor/work_plane.rs#L207",
    revisionLabel: "Family Editor fork · 43d993d48",
  },
  {
    id: "family-go-to-view",
    sourceId: "family-go-to-view",
    title: "Go To View",
    context: "Work Plane or sketch operation",
    group: "Family Editor",
    source: "editor/work_plane.rs:292",
    layout: "navigator",
    summary:
      "Place only compatible views in the chooser and keep double-click and Open View equivalent.",
    pages: [
      {
        name: "Overview",
        sections: [
          {
            title: "Work plane",
            text: "Ref. Level isn't parallel to this view. Open a view that shows it flat:",
          },
          {
            title: "Views",
            options: [
              "Floor Plan: Ref. Level",
              "Ceiling Plan: Ref. Level",
              "3D View: {3D}",
            ],
            selected: 0,
            multiple: false,
          },
        ],
      },
    ],
    actions: ["Open View", "Cancel"],
    variants: [
      "For a sweep’s path or profile the message names that plane. When no orthographic view shows it flat, only 3D View: {3D} is offered.",
    ],
    sourceLabel: "editor/work_plane.rs:292",
    url: "https://github.com/acpvarchitects/BIMCraft/blob/43d993d48737bea4ae95c88ba87caec9ffdd2ff5/crates/ui-egui/src/editor/work_plane.rs#L292",
    revisionLabel: "Family Editor fork · 43d993d48",
  },
  {
    id: "family-unsaved",
    sourceId: "family-unsaved",
    title: "Save changes to Cabinet?",
    context: "Close changed family tab",
    group: "Family Editor",
    source: "editor/tabs.rs:324",
    layout: "prompt",
    summary:
      "Keep the warning directly above the three choices. Present the specific load destination in the affirmative action.",
    pages: [
      {
        name: "Overview",
        sections: [
          {
            title: "Family changes",
            text: "The family has changes that are not loaded. If you close it without loading, they are lost.",
          },
        ],
      },
    ],
    actions: ["Load into Project and Close", "Close Without Loading", "Cancel"],
    sourceLabel: "editor/tabs.rs:324",
    url: "https://github.com/acpvarchitects/BIMCraft/blob/43d993d48737bea4ae95c88ba87caec9ffdd2ff5/crates/ui-egui/src/editor/tabs.rs#L324",
    revisionLabel: "Family Editor fork · 43d993d48",
  },
  {
    id: "family-unsaved-nested",
    sourceId: "family-unsaved",
    title: "Save changes to Sample Handle?",
    context: "Close changed nested family tab",
    group: "Family Editor",
    source: "editor/tabs.rs:324",
    layout: "prompt",
    summary:
      "Keep the warning directly above the three choices. Present the specific load destination in the affirmative action.",
    pages: [
      {
        name: "Overview",
        sections: [
          {
            title: "Family changes",
            text: "The family has changes that are not loaded. If you close it without loading, they are lost.",
          },
        ],
      },
    ],
    actions: ["Load into Family and Close", "Close Without Loading", "Cancel"],
    sourceLabel: "editor/tabs.rs:324",
    url: "https://github.com/acpvarchitects/BIMCraft/blob/43d993d48737bea4ae95c88ba87caec9ffdd2ff5/crates/ui-egui/src/editor/tabs.rs#L324",
    revisionLabel: "Family Editor fork · 43d993d48",
  },
  {
    id: "family-already-exists",
    sourceId: "family-already-exists",
    title: "Family Already Exists",
    context: "Load into Project",
    group: "Family Editor",
    source: "editor/exists.rs:428",
    layout: "prompt",
    summary:
      "Use full-width action choices and keep Cancel in the footer. Distinguish retaining parameter values from replacing them.",
    pages: [
      {
        name: "Overview",
        sections: [
          {
            title: "Existing family",
            text: "The family Cabinet you are loading is already in this project, defined differently. What would you like to do?",
          },
          {
            title: "Load options",
            options: [
              "Overwrite the existing version",
              "Overwrite the existing version and its parameter values",
            ],
            selected: 0,
            multiple: false,
          },
        ],
      },
    ],
    actions: ["Cancel"],
    sourceLabel: "editor/exists.rs:428",
    url: "https://github.com/acpvarchitects/BIMCraft/blob/43d993d48737bea4ae95c88ba87caec9ffdd2ff5/crates/ui-egui/src/editor/exists.rs#L428",
    revisionLabel: "Family Editor fork · 43d993d48",
  },
  {
    id: "family-already-exists-nested",
    sourceId: "family-already-exists",
    title: "Family Already Exists",
    context: "Load into Family",
    group: "Family Editor",
    source: "editor/exists.rs:428",
    layout: "prompt",
    summary:
      "Use full-width action choices and keep Cancel in the footer. Distinguish retaining parameter values from replacing them.",
    pages: [
      {
        name: "Overview",
        sections: [
          {
            title: "Existing family",
            text: "The family Cabinet you are loading is already in this family, defined differently. What would you like to do?",
          },
          {
            title: "Load options",
            options: [
              "Overwrite the existing version",
              "Overwrite the existing version and its parameter values",
            ],
            selected: 0,
            multiple: false,
          },
        ],
      },
    ],
    actions: ["Cancel"],
    sourceLabel: "editor/exists.rs:428",
    url: "https://github.com/acpvarchitects/BIMCraft/blob/43d993d48737bea4ae95c88ba87caec9ffdd2ff5/crates/ui-egui/src/editor/exists.rs#L428",
    revisionLabel: "Family Editor fork · 43d993d48",
  },
  {
    id: "shared-family-already-loaded",
    sourceId: "family-already-exists",
    title: "Shared Family Already Loaded",
    context: "Load a shared nested family into Project",
    group: "Family Editor",
    source: "editor/exists.rs:428",
    layout: "prompt",
    summary:
      "Name the shared family in the message. Keep the host and incoming versions as two explicit choices.",
    pages: [
      {
        name: "Overview",
        sections: [
          {
            title: "Shared family",
            text: "The shared family Sample Handle nested in this family is already loaded in the project. Which version should the project use?",
          },
          {
            title: "Version",
            options: [
              "Use the project's version",
              "Overwrite it with the version in this family",
            ],
            selected: 0,
            multiple: false,
          },
        ],
      },
    ],
    actions: ["Cancel"],
    sourceLabel: "editor/exists.rs:428",
    url: "https://github.com/acpvarchitects/BIMCraft/blob/43d993d48737bea4ae95c88ba87caec9ffdd2ff5/crates/ui-egui/src/editor/exists.rs#L428",
    revisionLabel: "Family Editor fork · 43d993d48",
  },
  {
    id: "shared-family-already-loaded-nested",
    sourceId: "family-already-exists",
    title: "Shared Family Already Loaded",
    context: "Load a shared nested family into Family",
    group: "Family Editor",
    source: "editor/exists.rs:428",
    layout: "prompt",
    summary:
      "Name the shared family in the message. Keep the host and incoming versions as two explicit choices.",
    pages: [
      {
        name: "Overview",
        sections: [
          {
            title: "Shared family",
            text: "The shared family Sample Handle nested in the family you are loading is already in this family. Which version should it use?",
          },
          {
            title: "Version",
            options: [
              "Use this family's version",
              "Overwrite it with the version in this family",
            ],
            selected: 0,
            multiple: false,
          },
        ],
      },
    ],
    actions: ["Cancel"],
    sourceLabel: "editor/exists.rs:428",
    url: "https://github.com/acpvarchitects/BIMCraft/blob/43d993d48737bea4ae95c88ba87caec9ffdd2ff5/crates/ui-egui/src/editor/exists.rs#L428",
    revisionLabel: "Family Editor fork · 43d993d48",
  },
  {
    id: "family-invalid-dimensions",
    sourceId: "family-already-exists",
    title: "Invalid Dimensions",
    context: "Load Family › Broken dimension references",
    group: "Family Editor",
    source: "editor/exists.rs:428",
    layout: "prompt",
    summary:
      "Place the reason above the single corrective action. Cancel remains available without changing the destination model.",
    pages: [
      {
        name: "Overview",
        sections: [
          {
            title: "Dimensions",
            text: "Dimensions of the family you are loading can't be kept: measure to references the family no longer has",
          },
          {
            title: "Load options",
            options: ["Delete Dimension(s)"],
            selected: 0,
            multiple: false,
          },
        ],
      },
    ],
    actions: ["Cancel"],
    sourceLabel: "editor/exists.rs:428",
    url: "https://github.com/acpvarchitects/BIMCraft/blob/43d993d48737bea4ae95c88ba87caec9ffdd2ff5/crates/ui-egui/src/editor/exists.rs#L428",
    revisionLabel: "Family Editor fork · 43d993d48",
  },
  {
    id: "family-constraints",
    sourceId: "family-constraints",
    title: "Constraints are not satisfied",
    context: "Family Types › Apply or OK",
    group: "Family Editor",
    source: "editor/dimensions.rs:1111",
    layout: "prompt",
    summary:
      "Keep the solver explanation next to the highlighted dimensions. Put the corrective action and Cancel next to each other.",
    pages: [
      {
        name: "Overview",
        sections: [
          {
            title: "Conflicting constraints",
            text: "A: Constraints are not satisfied: they can't all hold for these values (dimension Width)",
          },
        ],
      },
    ],
    actions: ["Remove Constraints", "Cancel"],
    preview: "dimension",
    variants: [
      "Constraint repair can follow Drag, Align, Modify or Family Types Apply/OK. Remove Constraints is available only when the solver identifies affected dimensions.",
    ],
    sourceLabel: "editor/dimensions.rs:1111",
    url: "https://github.com/acpvarchitects/BIMCraft/blob/43d993d48737bea4ae95c88ba87caec9ffdd2ff5/crates/ui-egui/src/editor/dimensions.rs#L1111",
    revisionLabel: "Family Editor fork · 43d993d48",
  },
  {
    id: "family-dimension-parameter",
    sourceId: "family-dimension-parameter",
    title: "Parameter Properties",
    context: "Dimension label › Create Parameter",
    group: "Family Editor",
    source: "editor/dimensions.rs:1161",
    layout: "form",
    summary:
      "Use a compact name and scope form next to the selected dimension. The created parameter starts at the dimension’s current value.",
    pages: [
      {
        name: "Overview",
        sections: [
          {
            title: "Parameter",
            fields: [
              ["Name", "Opening Width", "text"],
              ["Scope", "Type", "select", "Type|Instance"],
              ["Reporting Parameter", false, "check"],
            ],
          },
        ],
      },
    ],
    actions: ["OK", "Cancel"],
    preview: "dimension",
    variants: [
      "The same form creates a length parameter for a linear dimension or an angle parameter for an angular dimension.",
    ],
    sourceLabel: "editor/dimensions.rs:1161",
    url: "https://github.com/acpvarchitects/BIMCraft/blob/43d993d48737bea4ae95c88ba87caec9ffdd2ff5/crates/ui-egui/src/editor/dimensions.rs#L1161",
    revisionLabel: "Family Editor fork · 43d993d48",
  },
  {
    id: "family-nested-type-label",
    sourceId: "family-dimension-parameter",
    title: "Parameter Properties",
    context: "Nested instance label › Create Parameter",
    group: "Family Editor",
    source: "editor/dimensions.rs:1161",
    layout: "form",
    summary:
      "Replace the reporting switch with the nested family’s category. Leave name and scope as the two editable choices.",
    pages: [
      {
        name: "Overview",
        sections: [
          {
            title: "Parameter",
            fields: [
              ["Name", "Handle Type", "text"],
              ["Scope", "Type", "select", "Type|Instance"],
              ["Family Type of Furniture", "", "read"],
            ],
          },
        ],
      },
    ],
    actions: ["OK", "Cancel"],
    sourceLabel: "editor/dimensions.rs:1161",
    url: "https://github.com/acpvarchitects/BIMCraft/blob/43d993d48737bea4ae95c88ba87caec9ffdd2ff5/crates/ui-egui/src/editor/dimensions.rs#L1161",
    revisionLabel: "Family Editor fork · 43d993d48",
  },
  {
    id: "family-find-replace",
    sourceId: "family-find-replace",
    title: "Find/Replace",
    context: "Family Editor › Annotate",
    group: "Family Editor",
    source: "editor/find_replace.rs:77",
    layout: "form",
    summary:
      "Align the search and replacement fields, then keep both match options together. Separate Find All and Replace All from the Close action.",
    pages: [
      {
        name: "Overview",
        sections: [
          {
            title: "Find and replace",
            fields: [
              ["Find", "Oak", "text"],
              ["Replace with", "Birch", "text"],
              ["Match case", false, "check"],
              ["Match whole word only", true, "check"],
            ],
          },
          {
            title: "Scope",
            text: "In the family's text; what is in braces, a parameter, is left as it is.",
          },
        ],
      },
    ],
    actions: ["Find All", "Replace All", "Close"],
    sourceLabel: "editor/find_replace.rs:77",
    url: "https://github.com/acpvarchitects/BIMCraft/blob/43d993d48737bea4ae95c88ba87caec9ffdd2ff5/crates/ui-egui/src/editor/find_replace.rs#L77",
    revisionLabel: "Family Editor fork · 43d993d48",
  },
  {
    id: "recover-autosave",
    sourceId: "recover-autosave",
    title: "Recovery copy found",
    context: "Project and files",
    group: "Project and files",
    source: "autosave.rs:287",
    layout: "prompt",
    summary: "Put the affected project above three explicit recovery choices.",
    pages: [
      {
        name: "Overview",
        sections: [
          {
            title: "Recovery copy",
            fields: [["Project", "Sample House", "read"]],
          },
          {
            title: "Recovery options",
            text: "Recover opens the backup as unsaved work. Discard deletes it. Postpone keeps it for later.",
          },
        ],
      },
    ],
    actions: ["Postpone", "Discard", "Recover"],
    sourceLabel: "autosave.rs:287",
    url: "https://github.com/acpvarchitects/BIMCraft/blob/43d993d48737bea4ae95c88ba87caec9ffdd2ff5/crates/ui-egui/src/autosave.rs#L287",
    revisionLabel: "Family Editor fork · 43d993d48",
  },
  {
    id: "unsaved",
    sourceId: "unsaved",
    title: "Save changes to Sample House?",
    context: "Project and files",
    group: "Project and files",
    source: "lib.rs:7723",
    layout: "prompt",
    summary:
      "Name the project in the title and keep the consequence next to the save decision.",
    pages: [
      {
        name: "Overview",
        sections: [
          {
            title: "Unsaved changes",
            text: "Changes made since Sample House was last saved will be lost if the project closes without saving.",
          },
        ],
      },
    ],
    actions: ["Cancel", "Don't Save", "Save"],
    sourceLabel: "lib.rs:7723",
    url: "https://github.com/acpvarchitects/BIMCraft/blob/43d993d48737bea4ae95c88ba87caec9ffdd2ff5/crates/ui-egui/src/lib.rs#L7723",
    revisionLabel: "Family Editor fork · 43d993d48",
  },
  {
    id: "new-project",
    sourceId: "new-project",
    title: "New Project",
    context: "Project and files",
    group: "Project and files",
    source: "project_templates.rs:197",
    layout: "navigator",
    summary:
      "List recently used templates and preserve the explicit empty-project entry.",
    pages: [
      {
        name: "Overview",
        sections: [
          {
            title: "Start from a template",
            text: "No templates yet. Browse for a project template to add it to the list.",
            tools: ["Empty Project", "Browse…"],
          },
        ],
      },
    ],
    actions: ["Cancel"],
    variants: [
      "Saved templates appear ahead of Browse. Choosing one starts the project.",
    ],
    sourceLabel: "project_templates.rs:197",
    url: "https://github.com/acpvarchitects/BIMCraft/blob/43d993d48737bea4ae95c88ba87caec9ffdd2ff5/crates/ui-egui/src/project_templates.rs#L197",
    revisionLabel: "Family Editor fork · 43d993d48",
  },
  {
    id: "opening",
    sourceId: "opening",
    title: "Opening",
    context: "Project and files",
    group: "Project and files",
    source: "opening.rs:109",
    layout: "report",
    summary:
      "Show the file and current opening phase together. Keep cancellation reachable until it is acknowledged.",
    pages: [
      {
        name: "Overview",
        sections: [
          {
            title: "Project",
            fields: [
              ["File", "Sample House.bimc", "read"],
              ["Status", "Starting", "read"],
            ],
          },
        ],
      },
    ],
    actions: ["Cancel"],
    sourceLabel: "opening.rs:109",
    url: "https://github.com/acpvarchitects/BIMCraft/blob/43d993d48737bea4ae95c88ba87caec9ffdd2ff5/crates/ui-egui/src/opening.rs#L109",
    revisionLabel: "Family Editor fork · 43d993d48",
  },
  {
    id: "revit-import",
    sourceId: "revit-import",
    title: "Opening",
    context: "Project and files",
    group: "Project and files",
    source: "revit.rs:213",
    layout: "report",
    summary: "Show the Revit filename while the project reader runs.",
    pages: [
      {
        name: "Overview",
        sections: [
          {
            title: "Revit import",
            fields: [
              ["File", "Sample.rvt", "read"],
              ["Status", "Opening a Revit file", "read"],
            ],
          },
        ],
      },
    ],
    actions: [],
    sourceLabel: "revit.rs:213",
    url: "https://github.com/acpvarchitects/BIMCraft/blob/43d993d48737bea4ae95c88ba87caec9ffdd2ff5/crates/ui-egui/src/revit.rs#L213",
    revisionLabel: "Family Editor fork · 43d993d48",
  },
  {
    id: "revit-report",
    sourceId: "revit-report",
    title: "Revit import report",
    context: "Project and files",
    group: "Project and files",
    source: "revit.rs:233",
    layout: "report",
    summary:
      "Separate imported elements, omissions and diagnostic notes into scan-friendly groups.",
    pages: [
      {
        name: "Overview",
        sections: [
          {
            title: "Came in",
            text: "Walls, floors and levels.",
          },
          {
            title: "Left out",
            text: "Nothing was left out.",
          },
          {
            title: "Noted",
            text: "The reader lists conversion notes here when applicable.",
          },
        ],
      },
    ],
    actions: ["Copy Report", "Close"],
    sourceLabel: "revit.rs:233",
    url: "https://github.com/acpvarchitects/BIMCraft/blob/43d993d48737bea4ae95c88ba87caec9ffdd2ff5/crates/ui-egui/src/revit.rs#L233",
    revisionLabel: "Family Editor fork · 43d993d48",
  },
  {
    id: "installing",
    sourceId: "installing",
    title: "Updates",
    context: "Project and files",
    group: "Project and files",
    source: "updates.rs:72",
    layout: "report",
    summary:
      "Keep installation status in a small blocking window while the updater finishes.",
    pages: [
      {
        name: "Overview",
        sections: [
          {
            title: "Updates",
            text: "Installing update…",
          },
        ],
      },
    ],
    actions: [],
    sourceLabel: "updates.rs:72",
    url: "https://github.com/acpvarchitects/BIMCraft/blob/43d993d48737bea4ae95c88ba87caec9ffdd2ff5/crates/ui-egui/src/updates.rs#L72",
    revisionLabel: "Family Editor fork · 43d993d48",
  },
  {
    id: "cad-import",
    sourceId: "import-cad",
    title: "Import CAD",
    context: "Import and references",
    group: "Import and references",
    source: "cad.rs:83",
    layout: "form",
    summary: "Group appearance and units separately from coordinate placement.",
    pages: [
      {
        name: "Overview",
        sections: [
          {
            title: "Drawing",
            fields: [
              ["Name", "Ground floor.dxf", "text"],
              [
                "Colors",
                "Preserve",
                "select",
                "Preserve|Invert|Black and white",
              ],
              ["Layers", "Visible", "select", "Visible|All"],
              [
                "Import units",
                "Auto-Detect",
                "select",
                "Auto-Detect|mm|cm|m|ft|in",
              ],
            ],
          },
          {
            title: "Positioning",
            fields: [
              [
                "Positioning",
                "Auto - Origin to Origin",
                "select",
                "Auto - Center to Center|Auto - Origin to Origin|Auto - By Shared Coordinates",
              ],
              ["Acquire coordinates from it", false, "check"],
              ["Current view only", false, "check"],
            ],
          },
        ],
      },
    ],
    actions: ["Cancel", "OK"],
    sourceLabel: "cad.rs:83",
    url: "https://github.com/acpvarchitects/BIMCraft/blob/43d993d48737bea4ae95c88ba87caec9ffdd2ff5/crates/ui-egui/src/cad.rs#L83",
    revisionLabel: "Family Editor fork · 43d993d48",
  },
  {
    id: "cad-link",
    sourceId: "import-cad",
    title: "Link CAD",
    context: "Import and references",
    group: "Import and references",
    source: "cad.rs:83",
    layout: "form",
    summary: "Group appearance and units separately from coordinate placement.",
    pages: [
      {
        name: "Overview",
        sections: [
          {
            title: "Drawing",
            fields: [
              ["Name", "Ground floor.dxf", "text"],
              [
                "Colors",
                "Preserve",
                "select",
                "Preserve|Invert|Black and white",
              ],
              ["Layers", "Visible", "select", "Visible|All"],
              [
                "Import units",
                "Auto-Detect",
                "select",
                "Auto-Detect|mm|cm|m|ft|in",
              ],
            ],
          },
          {
            title: "Positioning",
            fields: [
              [
                "Positioning",
                "Auto - Origin to Origin",
                "select",
                "Auto - Center to Center|Auto - Origin to Origin|Auto - By Shared Coordinates",
              ],
              ["Acquire coordinates from it", false, "check"],
              ["Current view only", false, "check"],
            ],
          },
        ],
      },
    ],
    actions: ["Cancel", "OK"],
    sourceLabel: "cad.rs:83",
    url: "https://github.com/acpvarchitects/BIMCraft/blob/43d993d48737bea4ae95c88ba87caec9ffdd2ff5/crates/ui-egui/src/cad.rs#L83",
    revisionLabel: "Family Editor fork · 43d993d48",
  },
  {
    id: "point-cloud",
    sourceId: "point-cloud",
    title: "Point Cloud",
    context: "Import and references",
    group: "Import and references",
    source: "clouds.rs:52",
    layout: "form",
    summary: "Put scan sampling and coordinate placement in separate groups.",
    pages: [
      {
        name: "Overview",
        sections: [
          {
            title: "Point cloud",
            fields: [
              ["Name", "Survey.xyz", "text"],
              ["Units", "m", "select", "mm|cm|m|ft"],
              ["Spacing (mm)", "0", "number"],
            ],
          },
          {
            title: "Positioning",
            fields: [
              [
                "Positioning",
                "Auto - Center to Center",
                "select",
                "Auto - Center to Center|Auto - Origin to Origin|Auto - By Shared Coordinates",
              ],
              ["Acquire coordinates from it", false, "check"],
            ],
          },
        ],
      },
    ],
    actions: ["Cancel", "OK"],
    sourceLabel: "clouds.rs:52",
    url: "https://github.com/acpvarchitects/BIMCraft/blob/43d993d48737bea4ae95c88ba87caec9ffdd2ff5/crates/ui-egui/src/clouds.rs#L52",
    revisionLabel: "Family Editor fork · 43d993d48",
  },
  {
    id: "link-model",
    sourceId: "link-model",
    title: "Link Model",
    context: "Import and references",
    group: "Import and references",
    source: "links.rs:89",
    layout: "form",
    summary:
      "Keep the filename visible while choosing the coordinate relationship.",
    pages: [
      {
        name: "Overview",
        sections: [
          {
            title: "Linked model",
            fields: [["File", "Sample.ifc", "read"]],
          },
          {
            title: "Positioning",
            options: [
              "Auto - Origin to Origin",
              "Auto - Project Base Point to Project Base Point",
              "Auto - By Shared Coordinates",
            ],
            selected: 0,
            multiple: false,
          },
          {
            title: "Shared coordinates",
            fields: [["Its location", "Active location", "text"]],
          },
        ],
      },
    ],
    actions: ["Cancel", "OK"],
    sourceLabel: "links.rs:89",
    url: "https://github.com/acpvarchitects/BIMCraft/blob/43d993d48737bea4ae95c88ba87caec9ffdd2ff5/crates/ui-egui/src/links.rs#L89",
    revisionLabel: "Family Editor fork · 43d993d48",
  },
  {
    id: "paste-where",
    sourceId: "paste-where",
    title: "Paste in 3D",
    context: "Selection and editing",
    group: "Selection and editing",
    source: "clipboard.rs:458",
    layout: "prompt",
    summary:
      "Offer the two real placement methods together, each with its geometric consequence.",
    pages: [
      {
        name: "Overview",
        sections: [
          {
            title: "Where do the pasted elements go?",
            text: "Same Place keeps their original level and position. Position on Work Plane places the elements at the cursor.",
          },
        ],
      },
    ],
    actions: ["Cancel", "Same Place", "Position on Work Plane"],
    sourceLabel: "clipboard.rs:458",
    url: "https://github.com/acpvarchitects/BIMCraft/blob/43d993d48737bea4ae95c88ba87caec9ffdd2ff5/crates/ui-egui/src/clipboard.rs#L458",
    revisionLabel: "Family Editor fork · 43d993d48",
  },
  {
    id: "paste-project-levels",
    sourceId: "paste-choose",
    title: "Aligned to Selected Levels",
    context: "Selection and editing",
    group: "Selection and editing",
    source: "clipboard.rs:515",
    layout: "form",
    summary: "Keep eligible destinations together in a multi-select checklist.",
    pages: [
      {
        name: "Overview",
        sections: [
          {
            title: "Paste onto these levels",
            options: ["Level 1", "Level 2"],
            selected: 0,
            multiple: true,
          },
        ],
      },
    ],
    actions: ["Cancel", "OK"],
    sourceLabel: "clipboard.rs:515",
    url: "https://github.com/acpvarchitects/BIMCraft/blob/43d993d48737bea4ae95c88ba87caec9ffdd2ff5/crates/ui-egui/src/clipboard.rs#L515",
    revisionLabel: "Family Editor fork · 43d993d48",
  },
  {
    id: "paste-project-views",
    sourceId: "paste-choose",
    title: "Aligned to Selected Views",
    context: "Selection and editing",
    group: "Selection and editing",
    source: "clipboard.rs:515",
    layout: "form",
    summary: "Keep eligible destinations together in a multi-select checklist.",
    pages: [
      {
        name: "Overview",
        sections: [
          {
            title: "Paste into these views",
            options: ["Level 1", "Ceiling Plan – Level 1"],
            selected: 0,
            multiple: true,
          },
        ],
      },
    ],
    actions: ["Cancel", "OK"],
    sourceLabel: "clipboard.rs:515",
    url: "https://github.com/acpvarchitects/BIMCraft/blob/43d993d48737bea4ae95c88ba87caec9ffdd2ff5/crates/ui-egui/src/clipboard.rs#L515",
    revisionLabel: "Family Editor fork · 43d993d48",
  },
  {
    id: "selection-filter",
    sourceId: "selection-filter",
    title: "Filter",
    context: "Selection and editing",
    group: "Selection and editing",
    source: "filter.rs:91",
    layout: "table",
    summary:
      "Align each checked category with its selection count. Preserve the current grouping when applying the filter.",
    pages: [
      {
        name: "Overview",
        sections: [
          {
            title: "Group selection",
            fields: [["Filter by", "Category", "select", "Category|Type"]],
          },
          {
            title: "Selection",
            columns: ["Include", "Category", "Count"],
            rows: [
              ["✓", "Walls", "4"],
              ["✓", "Doors", "2"],
              ["✓", "Windows", "3"],
            ],
            tools: ["Check All", "Check None"],
            selectable: true,
          },
        ],
      },
    ],
    actions: ["Cancel", "OK"],
    sourceLabel: "filter.rs:91",
    url: "https://github.com/acpvarchitects/BIMCraft/blob/43d993d48737bea4ae95c88ba87caec9ffdd2ff5/crates/ui-egui/src/filter.rs#L91",
    revisionLabel: "Family Editor fork · 43d993d48",
  },
  {
    id: "select-by-id",
    sourceId: "select-by-id",
    title: "Select by ID",
    context: "Selection and editing",
    group: "Selection and editing",
    source: "inquiry.rs:119",
    layout: "form",
    summary:
      "Accept pasted identifiers in one field and put match feedback directly below it.",
    pages: [
      {
        name: "Overview",
        sections: [
          {
            title: "IDs, GUIDs or IFC GlobalIds",
            fields: [["Identifiers", "100005", "area"]],
          },
          {
            title: "Matches",
            text: "1 element",
          },
          {
            title: "Selection",
            fields: [
              ["Add to the selection", false, "check"],
              ["Show", true, "check"],
            ],
          },
        ],
      },
    ],
    actions: ["Cancel", "OK"],
    sourceLabel: "inquiry.rs:119",
    url: "https://github.com/acpvarchitects/BIMCraft/blob/43d993d48737bea4ae95c88ba87caec9ffdd2ff5/crates/ui-egui/src/inquiry.rs#L119",
    revisionLabel: "Family Editor fork · 43d993d48",
  },
  {
    id: "ids-of-selection",
    sourceId: "ids-of-selection",
    title: "IDs of Selection",
    context: "Selection and editing",
    group: "Selection and editing",
    source: "inquiry.rs:160",
    layout: "table",
    summary:
      "Keep the different identifier formats in separate selectable columns.",
    pages: [
      {
        name: "Overview",
        sections: [
          {
            title: "Selection",
            columns: ["Category", "Name", "ID", "GUID", "IFC GlobalId"],
            rows: [
              [
                "Wall",
                "Exterior wall",
                "100005",
                "00000000-0000-4000-8000-000000000005",
                "0000000010080000000005",
              ],
            ],
            tools: ["Copy IDs", "Copy GUIDs", "Copy IFC GlobalIds", "Copy All"],
            selectable: true,
          },
        ],
      },
    ],
    actions: ["Close"],
    sourceLabel: "inquiry.rs:160",
    url: "https://github.com/acpvarchitects/BIMCraft/blob/43d993d48737bea4ae95c88ba87caec9ffdd2ff5/crates/ui-egui/src/inquiry.rs#L160",
    revisionLabel: "Family Editor fork · 43d993d48",
  },
  {
    id: "purge-unused",
    sourceId: "purge-unused",
    title: "Purge Unused",
    context: "Selection and editing",
    group: "Selection and editing",
    source: "purge.rs:48",
    layout: "table",
    summary:
      "Keep unused-item counts beside the categories and make the scope of the purge visible.",
    pages: [
      {
        name: "Overview",
        sections: [
          {
            title: "Unused categories",
            columns: ["Include", "Category", "Unused"],
            rows: [
              ["✓", "Materials", "2"],
              ["✓", "Types", "1"],
            ],
            tools: [],
            selectable: true,
          },
          {
            title: "Undo",
            text: "Each category keeps a type. Undo can restore the items.",
          },
        ],
      },
    ],
    actions: ["Cancel", "Purge 3"],
    sourceLabel: "purge.rs:48",
    url: "https://github.com/acpvarchitects/BIMCraft/blob/43d993d48737bea4ae95c88ba87caec9ffdd2ff5/crates/ui-egui/src/purge.rs#L48",
    revisionLabel: "Family Editor fork · 43d993d48",
  },
  {
    id: "delete-rooms",
    sourceId: "delete-rooms",
    title: "Delete Rooms",
    context: "Selection and editing",
    group: "Selection and editing",
    source: "finishes.rs:141",
    layout: "prompt",
    summary:
      "Explain what happens to connected floors and ceilings before the deletion decision.",
    pages: [
      {
        name: "Overview",
        sections: [
          {
            title: "Connected finishes",
            text: "These rooms have connected floors or ceilings. Keep the finishes as ordinary elements or delete them with the rooms.",
          },
        ],
      },
    ],
    actions: ["Cancel", "Keep Them", "Delete Them Too"],
    sourceLabel: "finishes.rs:141",
    url: "https://github.com/acpvarchitects/BIMCraft/blob/43d993d48737bea4ae95c88ba87caec9ffdd2ff5/crates/ui-egui/src/finishes.rs#L141",
    revisionLabel: "Family Editor fork · 43d993d48",
  },
  {
    id: "group-split",
    sourceId: "group-split",
    title: "Create Group",
    context: "Selection and editing",
    group: "Selection and editing",
    source: "groups.rs:132",
    layout: "prompt",
    summary:
      "Show how many model and detail elements can be grouped separately.",
    pages: [
      {
        name: "Overview",
        sections: [
          {
            title: "Mixed selection",
            text: "Choose which elements to include in the new group.",
          },
        ],
      },
    ],
    actions: ["Cancel", "Detail elements only (2)", "Model elements only (4)"],
    sourceLabel: "groups.rs:132",
    url: "https://github.com/acpvarchitects/BIMCraft/blob/43d993d48737bea4ae95c88ba87caec9ffdd2ff5/crates/ui-egui/src/groups.rs#L132",
    revisionLabel: "Family Editor fork · 43d993d48",
  },
  {
    id: "group-conflict",
    sourceId: "group-conflict",
    title: "Group Changed",
    context: "Selection and editing",
    group: "Selection and editing",
    source: "groups.rs:539",
    layout: "prompt",
    summary:
      "Explain the instance variation before offering to ungroup or create a type.",
    pages: [
      {
        name: "Overview",
        sections: [
          {
            title: "Group edit",
            text: "This change would make a group differ from other groups of its type. Ungroup keeps the edit. Create New Type makes the changed group a type of its own.",
          },
        ],
      },
    ],
    actions: ["Cancel", "Ungroup", "Create New Type"],
    sourceLabel: "groups.rs:539",
    url: "https://github.com/acpvarchitects/BIMCraft/blob/43d993d48737bea4ae95c88ba87caec9ffdd2ff5/crates/ui-egui/src/groups.rs#L539",
    revisionLabel: "Family Editor fork · 43d993d48",
  },
  {
    id: "work-plane",
    sourceId: "work-plane",
    title: "Work Plane",
    context: "Selection and editing",
    group: "Selection and editing",
    source: "workplane.rs:267",
    layout: "form",
    summary:
      "Show the current plane above the new placement method. Keep normal offset beside the selected method.",
    pages: [
      {
        name: "Overview",
        sections: [
          {
            title: "Current Work Plane",
            fields: [
              ["Name", "Level 1", "read"],
              ["Show", true, "check"],
            ],
          },
          {
            title: "Specify a new Work Plane",
            options: [
              "Name",
              "Pick a plane",
              "Pick a line and use the work plane it was sketched in",
              "Pick three points",
            ],
            selected: 0,
            multiple: false,
          },
          {
            title: "Placement",
            fields: [
              ["Name", "Level 1", "select", "Level 1|Level 2"],
              ["Offset", "0 mm", "text"],
            ],
          },
        ],
      },
    ],
    actions: ["Cancel", "OK"],
    variants: [
      "Dissociate is available when the current plane follows a reference plane.",
    ],
    sourceLabel: "workplane.rs:267",
    url: "https://github.com/acpvarchitects/BIMCraft/blob/43d993d48737bea4ae95c88ba87caec9ffdd2ff5/crates/ui-egui/src/workplane.rs#L267",
    revisionLabel: "Family Editor fork · 43d993d48",
  },
  {
    id: "curtain-pattern",
    sourceId: "curtain-pattern",
    title: "Edit Pattern",
    context: "Fabrication and structure",
    group: "Fabrication and structure",
    source: "curtain.rs:895",
    layout: "navigator",
    summary:
      "Separate horizontal and vertical grid definitions from mullion junctions and the smallest-panel check.",
    pages: [
      {
        name: "Grid",
        sections: [
          {
            title: "Vertical Grid",
            fields: [
              [
                "Layout",
                "Fixed distance",
                "select",
                "Fixed distance|Fixed number",
              ],
              ["Spacing", "1500 mm", "text"],
            ],
          },
          {
            title: "Horizontal Grid",
            fields: [
              ["Spacing", "3000 mm", "text"],
              ["Restart pattern at levels crossing", true, "check"],
            ],
          },
        ],
      },
      {
        name: "Mullions",
        sections: [
          {
            title: "Intersections",
            fields: [
              [
                "Borders",
                "Of One Size, Runs Through",
                "select",
                "Of One Size, Runs Through|Vertical Mullions|Horizontal Mullions",
              ],
            ],
          },
          {
            title: "Panel selection",
            text: "Click a panel or a mullion to set its type. Shift adds to the selection.",
          },
        ],
      },
      {
        name: "Smallest Panel",
        sections: [
          {
            title: "Limits",
            fields: [["Smallest Panel", "150 mm", "text"]],
          },
        ],
      },
    ],
    actions: ["Apply", "Cancel", "OK"],
    sourceLabel: "curtain.rs:895",
    url: "https://github.com/acpvarchitects/BIMCraft/blob/43d993d48737bea4ae95c88ba87caec9ffdd2ff5/crates/ui-egui/src/curtain.rs#L895",
    revisionLabel: "Family Editor fork · 43d993d48",
  },
  {
    id: "curtain-malformed",
    sourceId: "curtain-malformed",
    title: "Curtain Wall",
    context: "Fabrication and structure",
    group: "Fabrication and structure",
    source: "curtain.rs:998",
    layout: "prompt",
    summary:
      "Name the affected curtain wall and the two recovery paths for a panel that is too small.",
    pages: [
      {
        name: "Overview",
        sections: [
          {
            title: "Panel size",
            text: "A segment of this curtain wall is too small for a panel. Remove the last interior grid or return to editing.",
          },
        ],
      },
    ],
    actions: ["I will fix it myself", "Remove last interior grid"],
    sourceLabel: "curtain.rs:998",
    url: "https://github.com/acpvarchitects/BIMCraft/blob/43d993d48737bea4ae95c88ba87caec9ffdd2ff5/crates/ui-egui/src/curtain.rs#L998",
    revisionLabel: "Family Editor fork · 43d993d48",
  },
  {
    id: "reinforce",
    sourceId: "reinforce",
    title: "Reinforce beam 100005",
    context: "Fabrication and structure",
    group: "Fabrication and structure",
    source: "reinforce.rs:463",
    layout: "navigator",
    summary:
      "Organize the selected host’s reinforcement by bar group, material and check settings.",
    pages: [
      {
        name: "Bars",
        sections: [
          {
            title: "Bottom bars",
            fields: [
              ["Count", "2", "number"],
              ["Diameter", "16 mm", "text"],
              ["Hook", "0 mm", "text"],
            ],
          },
          {
            title: "Top bars",
            fields: [
              ["Count", "2", "number"],
              ["Diameter", "12 mm", "text"],
            ],
          },
          {
            title: "Stirrups",
            fields: [
              ["Diameter", "8 mm", "text"],
              ["Spacing", "150 mm", "text"],
            ],
          },
        ],
      },
      {
        name: "Steel",
        sections: [
          {
            title: "Preset",
            fields: [
              ["Preset", "—", "text"],
              ["Save as", "", "text"],
            ],
          },
          {
            title: "Steel",
            fields: [
              ["Cover", "30 mm", "text"],
              ["Grade", "CA-50", "text"],
              ["Stirrup grade", "CA-50", "text"],
              ["Clearance", "25 mm", "text"],
            ],
          },
        ],
      },
      {
        name: "Check",
        sections: [
          {
            title: "Check",
            fields: [
              ["Standard", "None", "select", "None|Eurocode 2"],
              ["Exposure class", "XC1", "text"],
              ["fck (MPa)", "30", "number"],
              ["fyk (MPa)", "500", "number"],
            ],
          },
        ],
      },
    ],
    actions: ["Remove Bars", "Cancel", "OK"],
    variants: [
      "Host category and selection count set the title. Beam, column, slab, wall and foundation reinforcement expose host-specific bar groups.",
    ],
    sourceLabel: "reinforce.rs:463",
    url: "https://github.com/acpvarchitects/BIMCraft/blob/43d993d48737bea4ae95c88ba87caec9ffdd2ff5/crates/ui-egui/src/reinforce.rs#L463",
    revisionLabel: "Family Editor fork · 43d993d48",
  },
  {
    id: "steel",
    sourceId: "steel",
    title: "Quantities",
    context: "Fabrication and structure",
    group: "Fabrication and structure",
    source: "steel.rs:390",
    layout: "table",
    summary:
      "Keep the view scope and level above the results. The Cut Plan gets its own stock-length controls.",
    pages: [
      {
        name: "Materials",
        sections: [
          {
            title: "Scope",
            fields: [
              [
                "Level",
                "Whole project",
                "select",
                "Whole project|Level 1|Level 2",
              ],
              ["Only the selected elements", false, "check"],
            ],
          },
          {
            title: "Materials",
            columns: ["Material", "Quantity"],
            rows: [
              ["Concrete", "12.0 m³"],
              ["Steel", "185 kg"],
            ],
            tools: [],
            selectable: true,
          },
        ],
      },
      {
        name: "Steel List",
        sections: [
          {
            title: "Steel List",
            columns: ["Mark", "Diameter", "Count", "Length"],
            rows: [
              ["B1", "16 mm", "4", "4.2 m"],
              ["S1", "8 mm", "18", "1.1 m"],
            ],
            tools: [],
            selectable: true,
          },
        ],
      },
      {
        name: "Cut Plan",
        sections: [
          {
            title: "Stock",
            fields: [
              ["Stock length", "12000 mm", "text"],
              ["Kerf", "3 mm", "text"],
              ["Minimum offcut", "300 mm", "text"],
            ],
          },
          {
            title: "Stock bars",
            columns: ["Stock", "Cuts", "Offcut"],
            rows: [["1", "4200 + 4200 mm", "3594 mm"]],
            tools: ["Calculate"],
            selectable: true,
          },
        ],
      },
    ],
    actions: ["Export…", "Create Schedules", "Close"],
    sourceLabel: "steel.rs:390",
    url: "https://github.com/acpvarchitects/BIMCraft/blob/43d993d48737bea4ae95c88ba87caec9ffdd2ff5/crates/ui-egui/src/steel.rs#L390",
    revisionLabel: "Family Editor fork · 43d993d48",
  },
  {
    id: "export-dialog",
    sourceId: "export-dialog",
    title: "Export",
    context: "Publish and print",
    group: "Publish and print",
    source: "export/mod.rs:332",
    layout: "navigator",
    summary:
      "Keep output format, source views and format-specific settings in one window, with the final action tied to the destination.",
    pages: [
      {
        name: "Destination",
        sections: [
          {
            title: "Output",
            fields: [
              ["Destination", "File", "select", "File|Printer"],
              ["Format", "PDF", "select", "PDF|SVG|PNG|DXF|IFC|CSV"],
              ["Print set", "Current view", "select", "Current view|Print set"],
              ["View", "Level 1", "read"],
            ],
          },
        ],
      },
      {
        name: "Page",
        sections: [
          {
            title: "Paper",
            fields: [
              ["Paper", "A3", "select", "A4|A3|Custom"],
              ["Orientation", "Landscape", "select", "Auto|Portrait|Landscape"],
              ["Scale", "Fit to page", "select", "Original|Fit to page"],
              ["Placement", "Center", "text"],
            ],
          },
        ],
      },
      {
        name: "Format",
        sections: [
          {
            title: "PDF",
            fields: [
              ["Colour", "Colour", "select", "Colour|Greyscale"],
              ["Output", "Vector", "select", "Vector|Raster"],
            ],
          },
          {
            title: "PDF Settings",
            text: "Set archive, PDF version and document metadata from PDF Settings.",
          },
        ],
      },
    ],
    actions: ["Cancel", "Export…"],
    variants: [
      "Selecting a printer changes the affirmative action to Print. Model and table formats expose different scope and format choices.",
    ],
    sourceLabel: "export/mod.rs:332",
    url: "https://github.com/acpvarchitects/BIMCraft/blob/43d993d48737bea4ae95c88ba87caec9ffdd2ff5/crates/ui-egui/src/export/mod.rs#L332",
    revisionLabel: "Family Editor fork · 43d993d48",
  },
  {
    id: "export-pdf-settings",
    sourceId: "export-pdf-settings",
    title: "PDF Settings",
    context: "Publish and print",
    group: "Publish and print",
    source: "export/mod.rs:381",
    layout: "form",
    summary:
      "Separate archival compatibility from the document’s descriptive metadata.",
    pages: [
      {
        name: "Overview",
        sections: [
          {
            title: "Format",
            fields: [
              ["Archive", "None", "select", "None|PDF/A-2b"],
              ["Version", "1.7", "text"],
            ],
          },
          {
            title: "Document",
            fields: [
              ["Title", "Sample House", "text"],
              ["Author", "", "text"],
              ["Subject", "", "text"],
              ["Creator", "BIMCraft", "text"],
              ["Producer", "BIMCraft", "text"],
            ],
          },
        ],
      },
    ],
    actions: ["OK"],
    sourceLabel: "export/mod.rs:381",
    url: "https://github.com/acpvarchitects/BIMCraft/blob/43d993d48737bea4ae95c88ba87caec9ffdd2ff5/crates/ui-egui/src/export/mod.rs#L381",
    revisionLabel: "Family Editor fork · 43d993d48",
  },
  {
    id: "print-sets",
    sourceId: "print-sets",
    title: "Print Sets",
    context: "Publish and print",
    group: "Publish and print",
    source: "printsets.rs:120",
    layout: "table",
    summary:
      "Keep set management above the searchable view and sheet checklist.",
    pages: [
      {
        name: "Overview",
        sections: [
          {
            title: "Set",
            fields: [
              [
                "Name",
                "Ground floor issue",
                "select",
                "Ground floor issue|<in-session>",
              ],
              ["Search", "", "text"],
              ["Show", "Sheets", "select", "Sheets|Views"],
            ],
          },
          {
            title: "Views and sheets",
            columns: ["Include", "Name"],
            rows: [
              ["✓", "A101 – Ground Floor"],
              ["✓", "A102 – Sections"],
              [" ", "Level 1"],
            ],
            tools: [
              "Check All",
              "Check None",
              "Save",
              "Save As…",
              "Revert",
              "Rename…",
              "Delete",
            ],
            selectable: true,
          },
        ],
      },
    ],
    actions: ["Cancel", "OK"],
    variants: [
      "Inline Rename and Save As name editors are available in the set toolbar.",
    ],
    sourceLabel: "printsets.rs:120",
    url: "https://github.com/acpvarchitects/BIMCraft/blob/43d993d48737bea4ae95c88ba87caec9ffdd2ff5/crates/ui-egui/src/printsets.rs#L120",
    revisionLabel: "Family Editor fork · 43d993d48",
  },
  {
    id: "name-print-set",
    sourceId: "name-print-set",
    title: "Create Print Set",
    context: "Publish and print",
    group: "Publish and print",
    source: "printsets.rs:286",
    layout: "form",
    summary: "Keep the picked-view count visible while naming the new set.",
    pages: [
      {
        name: "Overview",
        sections: [
          {
            title: "Selection",
            text: "A print set of the 2 views and sheets picked.",
          },
          {
            title: "Print set",
            fields: [["Name", "Ground floor issue", "text"]],
          },
        ],
      },
    ],
    actions: ["Cancel", "OK"],
    sourceLabel: "printsets.rs:286",
    url: "https://github.com/acpvarchitects/BIMCraft/blob/43d993d48737bea4ae95c88ba87caec9ffdd2ff5/crates/ui-egui/src/printsets.rs#L286",
    revisionLabel: "Family Editor fork · 43d993d48",
  },
  {
    id: "publisher",
    sourceId: "publisher",
    title: "Publisher",
    context: "Publish and print",
    group: "Publish and print",
    source: "publisher.rs:392",
    layout: "navigator",
    summary:
      "Keep destination and overwrite settings visible beside the folders, formats and print sets being published.",
    pages: [
      {
        name: "Publishing set",
        sections: [
          {
            title: "Output",
            fields: [
              ["Destination", "Issue", "text"],
              ["Overwrite existing files", false, "check"],
            ],
          },
          {
            title: "Folders and print sets",
            columns: ["Folder", "Print set", "Format"],
            rows: [
              ["Drawings", "Ground floor issue", "PDF"],
              ["Models", "Project", "IFC"],
            ],
            tools: ["Add Folder", "Print Sets…"],
            selectable: true,
          },
        ],
      },
      {
        name: "Publishing sets",
        sections: [
          {
            title: "Sets",
            columns: ["Name", "Destination"],
            rows: [["Ground floor issue", "Issue"]],
            tools: ["New…", "Import…", "Export…"],
            selectable: true,
          },
        ],
      },
    ],
    actions: ["Close", "Save", "Publish"],
    sourceLabel: "publisher.rs:392",
    url: "https://github.com/acpvarchitects/BIMCraft/blob/43d993d48737bea4ae95c88ba87caec9ffdd2ff5/crates/ui-egui/src/publisher.rs#L392",
    revisionLabel: "Family Editor fork · 43d993d48",
  },
  {
    id: "publisher-rule",
    sourceId: "publisher-rule",
    title: "File Names",
    context: "Publish and print",
    group: "Publish and print",
    source: "publisher.rs:854",
    layout: "form",
    summary:
      "Put the live filename example immediately below its template and the available parameters below the example.",
    pages: [
      {
        name: "Overview",
        sections: [
          {
            title: "File naming",
            fields: [
              ["Combine into one file", false, "check"],
              ["Name of each file", "{SHEET_NUMBER} – {SHEET_NAME}", "text"],
              ["For example", "A101 – Ground Floor", "read"],
            ],
          },
          {
            title: "Add a parameter",
            columns: ["Group", "Parameter"],
            rows: [
              ["Views and sheets", "Sheet Number"],
              ["Views and sheets", "Sheet Name"],
              ["Project Information", "Project Name"],
            ],
            tools: ["Separator", "Clear"],
            selectable: true,
          },
        ],
      },
    ],
    actions: ["Cancel", "OK"],
    sourceLabel: "publisher.rs:854",
    url: "https://github.com/acpvarchitects/BIMCraft/blob/43d993d48737bea4ae95c88ba87caec9ffdd2ff5/crates/ui-egui/src/publisher.rs#L854",
    revisionLabel: "Family Editor fork · 43d993d48",
  },
  {
    id: "publisher-settings",
    sourceId: "publisher-settings",
    title: "PDF Settings",
    context: "Publish · PDF",
    group: "Publish and print",
    source: "publisher.rs:946",
    layout: "form",
    summary:
      "Present only the options supported by the selected publishing format.",
    pages: [
      {
        name: "Page",
        sections: [
          {
            title: "Page",
            fields: [
              [
                "Paper",
                "A3",
                "select",
                "The drawing’s own|A4|A3|A2|A1|A0|Letter|Custom size",
              ],
              ["Orientation", "Auto", "select", "Auto|Portrait|Landscape"],
              ["Scale", "Original", "select", "Original|Fit to page|1 :"],
              ["Margin", "10 mm", "number"],
              [
                "Placement",
                "Centre",
                "select",
                "Top left|Top centre|Top right|Middle left|Centre|Middle right|Bottom left|Bottom centre|Bottom right",
              ],
            ],
          },
          {
            title: "Drawing",
            fields: [
              [
                "Colour",
                "Colour",
                "select",
                "Colour|Greyscale|Black and white",
              ],
              ["Hairlines", false, "check"],
            ],
          },
          {
            title: "Content",
            fields: [
              ["Output", "Vector", "select", "Vector|Raster"],
              ["Draw cut marks", false, "check"],
            ],
          },
        ],
      },
      {
        name: "Document",
        sections: [
          {
            title: "Document",
            fields: [
              [
                "Archive",
                "None",
                "select",
                "None|PDF/A-1b|PDF/A-2b|PDF/A-2u|PDF/A-3b|PDF/A-4",
              ],
              ["Version", "1.7", "select", "1.4|1.5|1.6|1.7|2.0"],
              ["Title", "Sample House", "text"],
              ["Author", "", "text"],
              ["Subject", "", "text"],
              ["Creator", "BIMCraft", "text"],
              ["Producer", "BIMCraft", "text"],
            ],
          },
        ],
      },
    ],
    actions: ["Cancel", "OK"],
    sourceLabel: "publisher.rs:946",
    url: "https://github.com/acpvarchitects/BIMCraft/blob/43d993d48737bea4ae95c88ba87caec9ffdd2ff5/crates/ui-egui/src/publisher.rs#L946",
    revisionLabel: "Family Editor fork · 43d993d48",
  },
  {
    id: "title-blocks-dialog",
    sourceId: "title-blocks-dialog",
    title: "Title Blocks",
    context: "Publish and print",
    group: "Publish and print",
    source: "titleblocks.rs:581",
    layout: "navigator",
    summary:
      "Keep the selected title block and its editable fields together. Separate sheet-specific values from project-wide defaults.",
    pages: [
      {
        name: "Title block",
        sections: [
          {
            title: "Title blocks",
            columns: ["Name", "Paper"],
            rows: [["Sample title block", "A3"]],
            tools: ["New", "Duplicate", "Delete", "Import DXF…"],
            selectable: true,
          },
          {
            title: "Identity",
            fields: [["Name", "Sample title block", "text"]],
          },
        ],
      },
      {
        name: "Fields",
        sections: [
          {
            title: "Fields",
            columns: ["Key", "Scope", "Default"],
            rows: [
              ["PROJECT", "Project", "Sample House"],
              ["SHEET_NAME", "Sheet", "Ground Floor"],
              ["SHEET_NUMBER", "Sheet", "A101"],
              ["REVISION", "Sheet", "01"],
            ],
            tools: [],
            selectable: true,
          },
        ],
      },
      {
        name: "Preview",
        sections: [
          {
            title: "Preview values",
            fields: [
              ["Sheet Name", "Ground Floor", "text"],
              ["Sheet Number", "A101", "text"],
              ["Scale", "1:100", "text"],
            ],
          },
        ],
      },
    ],
    actions: ["Apply", "Cancel", "OK"],
    sourceLabel: "titleblocks.rs:581",
    url: "https://github.com/acpvarchitects/BIMCraft/blob/43d993d48737bea4ae95c88ba87caec9ffdd2ff5/crates/ui-egui/src/titleblocks.rs#L581",
    revisionLabel: "Family Editor fork · 43d993d48",
  },
  {
    id: "plugins",
    sourceId: "plugins",
    title: "Plugins",
    context: "Extensions and collaboration",
    group: "Extensions and collaboration",
    source: "plugins.rs:396",
    layout: "report",
    summary:
      "Keep the plugin folder, available plugins and activity log in separate groups.",
    pages: [
      {
        name: "Overview",
        sections: [
          {
            title: "Folder",
            fields: [["Folder", "Plugins", "read"]],
          },
          {
            title: "Plugins",
            text: "No plugins in the folder.",
          },
          {
            title: "Log",
            text: "Nothing yet.",
          },
        ],
      },
    ],
    actions: ["Refresh", "Close"],
    sourceLabel: "plugins.rs:396",
    url: "https://github.com/acpvarchitects/BIMCraft/blob/43d993d48737bea4ae95c88ba87caec9ffdd2ff5/crates/ui-egui/src/plugins.rs#L396",
    revisionLabel: "Family Editor fork · 43d993d48",
  },
  {
    id: "plugin-report",
    sourceId: "plugin-report",
    title: "Plugin report",
    context: "Extensions and collaboration",
    group: "Extensions and collaboration",
    source: "plugins.rs:340",
    layout: "report",
    summary:
      "Use the plugin-supplied title and keep copying the report separate from dismissal.",
    pages: [
      {
        name: "Overview",
        sections: [
          {
            title: "Report",
            text: "No items to display in this example.",
          },
        ],
      },
    ],
    actions: ["Copy", "Close"],
    variants: ["The issuing plugin supplies the report title and contents."],
    sourceLabel: "plugins.rs:340",
    url: "https://github.com/acpvarchitects/BIMCraft/blob/43d993d48737bea4ae95c88ba87caec9ffdd2ff5/crates/ui-egui/src/plugins.rs#L340",
    revisionLabel: "Family Editor fork · 43d993d48",
  },
  {
    id: "pyaddins-python",
    sourceId: "pyaddins-python",
    title: "Python",
    context: "Extensions and collaboration",
    group: "Extensions and collaboration",
    source: "pyaddins.rs:822",
    layout: "form",
    summary:
      "Group interpreter discovery, the editor path and assistant-skill installation separately.",
    pages: [
      {
        name: "Overview",
        sections: [
          {
            title: "Interpreter",
            fields: [
              ["Path to Python", "python3", "text"],
              ["Editor", "", "text"],
            ],
          },
          {
            title: "AI agents",
            text: "The native application offers installation of BIMCraft’s PyAddins skill.",
          },
        ],
      },
    ],
    actions: ["Find Again", "Cancel", "OK"],
    variants: [
      "Install Skill or Reinstall Skill is available according to detection state.",
    ],
    sourceLabel: "pyaddins.rs:822",
    url: "https://github.com/acpvarchitects/BIMCraft/blob/43d993d48737bea4ae95c88ba87caec9ffdd2ff5/crates/ui-egui/src/pyaddins.rs#L822",
    revisionLabel: "Family Editor fork · 43d993d48",
  },
  {
    id: "pyaddins-new",
    sourceId: "pyaddins-new",
    title: "New Script",
    context: "Extensions and collaboration",
    group: "Extensions and collaboration",
    source: "pyaddins.rs:900",
    layout: "form",
    summary: "Keep the script name and its collision feedback together.",
    pages: [
      {
        name: "Overview",
        sections: [
          {
            title: "Script",
            fields: [["Name", "Room finish summary", "text"]],
          },
        ],
      },
    ],
    actions: ["Cancel", "Create"],
    sourceLabel: "pyaddins.rs:900",
    url: "https://github.com/acpvarchitects/BIMCraft/blob/43d993d48737bea4ae95c88ba87caec9ffdd2ff5/crates/ui-egui/src/pyaddins.rs#L900",
    revisionLabel: "Family Editor fork · 43d993d48",
  },
  {
    id: "run-script",
    sourceId: "run-script",
    title: "Run Script",
    context: "Extensions and collaboration",
    group: "Extensions and collaboration",
    source: "script.rs:70",
    layout: "form",
    summary:
      "Give the command text room and keep Try separate from Run. The native Run action creates one undo step.",
    pages: [
      {
        name: "Overview",
        sections: [
          {
            title: "Commands",
            fields: [
              ["One command per line", "# Sample House commands", "area"],
            ],
          },
          {
            title: "Preview",
            text: "Try shows what the commands would do before they are run.",
          },
        ],
      },
    ],
    actions: ["Close", "Try", "Run"],
    sourceLabel: "script.rs:70",
    url: "https://github.com/acpvarchitects/BIMCraft/blob/43d993d48737bea4ae95c88ba87caec9ffdd2ff5/crates/ui-egui/src/script.rs#L70",
    revisionLabel: "Family Editor fork · 43d993d48",
  },
  {
    id: "cowork",
    sourceId: "cowork",
    title: "Co-Work",
    context: "Extensions and collaboration",
    group: "Extensions and collaboration",
    source: "cowork.rs:589",
    layout: "navigator",
    summary:
      "Keep the host’s permissions distinct from the guest’s join controls and current-session status.",
    pages: [
      {
        name: "Host",
        sections: [
          {
            title: "Host this project",
            text: "Start a Co-Work session for the current project.",
          },
          {
            title: "Session",
            tools: ["Start Co-Work"],
          },
        ],
      },
      {
        name: "Join",
        sections: [
          {
            title: "Join a session",
            fields: [
              ["Address", "", "text"],
              ["Code", "", "text"],
            ],
          },
          {
            title: "Connection",
            tools: ["Join", "Ask to Join"],
          },
        ],
      },
      {
        name: "Session",
        sections: [
          {
            title: "Host permissions",
            fields: [
              ["Guests may edit", false, "check"],
              ["Others may ask to join without the code", false, "check"],
              ["Guests without an AI key may use mine", false, "check"],
            ],
          },
          {
            title: "Guests",
            text: "Nobody has joined yet.",
          },
        ],
      },
    ],
    actions: ["Close"],
    variants: [
      "A host can make a guest host, remove a guest or end the session. A guest can leave.",
    ],
    sourceLabel: "cowork.rs:589",
    url: "https://github.com/acpvarchitects/BIMCraft/blob/43d993d48737bea4ae95c88ba87caec9ffdd2ff5/crates/ui-egui/src/cowork.rs#L589",
    revisionLabel: "Family Editor fork · 43d993d48",
  },
  {
    id: "cowork-quit",
    sourceId: "cowork-quit",
    title: "End the Co-Work session?",
    context: "Extensions and collaboration",
    group: "Extensions and collaboration",
    source: "cowork.rs:391",
    layout: "prompt",
    summary: "Explain the handover option before the host closes the session.",
    pages: [
      {
        name: "Overview",
        sections: [
          {
            title: "Session handover",
            text: "Hand Over and Close makes the first guest the host. End and Close ends the session for everyone.",
          },
        ],
      },
    ],
    actions: ["Cancel", "End and Close", "Hand Over and Close"],
    sourceLabel: "cowork.rs:391",
    url: "https://github.com/acpvarchitects/BIMCraft/blob/43d993d48737bea4ae95c88ba87caec9ffdd2ff5/crates/ui-egui/src/cowork.rs#L391",
    revisionLabel: "Family Editor fork · 43d993d48",
  },
  {
    id: "cowork-lend",
    sourceId: "cowork-lend",
    title: "Lend your AI key?",
    context: "Extensions and collaboration",
    group: "Extensions and collaboration",
    source: "cowork/chat.rs:321",
    layout: "prompt",
    summary:
      "Keep the billing consequence next to the choice about this session.",
    pages: [
      {
        name: "Overview",
        sections: [
          {
            title: "Session chat",
            text: "Let this session’s chat use your AI key for others who have none? Their requests are billed to your account.",
          },
        ],
      },
    ],
    actions: ["Don't", "Lend it"],
    sourceLabel: "cowork/chat.rs:321",
    url: "https://github.com/acpvarchitects/BIMCraft/blob/43d993d48737bea4ae95c88ba87caec9ffdd2ff5/crates/ui-egui/src/cowork/chat.rs#L321",
    revisionLabel: "Family Editor fork · 43d993d48",
  },
  {
    id: "cowork-knock",
    sourceId: "cowork-knock",
    title: "Someone asks to join",
    context: "Extensions and collaboration",
    group: "Extensions and collaboration",
    source: "cowork/door.rs:64",
    layout: "prompt",
    summary: "Put the human verification code beside the join decision.",
    pages: [
      {
        name: "Overview",
        sections: [
          {
            title: "Join request",
            fields: [["Verification digits", "123 456", "read"]],
          },
          {
            title: "Verify with the guest",
            text: "Ask the guest to read out the digits shown on their screen.",
          },
        ],
      },
    ],
    actions: ["Turn Away", "Let In"],
    sourceLabel: "cowork/door.rs:64",
    url: "https://github.com/acpvarchitects/BIMCraft/blob/43d993d48737bea4ae95c88ba87caec9ffdd2ff5/crates/ui-egui/src/cowork/door.rs#L64",
    revisionLabel: "Family Editor fork · 43d993d48",
  },
  {
    id: "publisher-settings-ifc",
    sourceId: "publisher-settings",
    title: "IFC Settings",
    context: "Publish · IFC",
    group: "Publish and print",
    source: "publisher.rs:946",
    layout: "form",
    summary:
      "Put the IFC coordinate origin beside the selected print set. The export format determines the schema.",
    pages: [
      {
        name: "Coordinates",
        sections: [
          {
            title: "IFC",
            fields: [
              [
                "Coordinates from",
                "Internal origin",
                "select",
                "Internal origin|Project Base Point|Survey Point|Shared coordinates",
              ],
            ],
          },
        ],
      },
    ],
    actions: ["Cancel", "OK"],
    sourceLabel: "publisher.rs:946",
    url: "https://github.com/acpvarchitects/BIMCraft/blob/43d993d48737bea4ae95c88ba87caec9ffdd2ff5/crates/ui-egui/src/publisher.rs#L946",
    revisionLabel: "Family Editor fork · 43d993d48",
  },
  {
    id: "publisher-settings-jpeg",
    sourceId: "publisher-settings",
    title: "JPEG Settings",
    context: "Publish · JPEG",
    group: "Publish and print",
    source: "publisher.rs:946",
    layout: "form",
    summary:
      "Group JPEG compression and resolution above its drawing and page controls.",
    pages: [
      {
        name: "Image",
        sections: [
          {
            title: "Image",
            fields: [
              ["Quality", "90", "number"],
              ["Resolution", "300 dpi", "number"],
            ],
          },
          {
            title: "Page",
            fields: [
              [
                "Paper",
                "A3",
                "select",
                "The drawing’s own|A4|A3|A2|A1|A0|Letter|Custom size",
              ],
              ["Orientation", "Auto", "select", "Auto|Portrait|Landscape"],
              ["Scale", "Original", "select", "Original|Fit to page|1 :"],
              ["Margin", "10 mm", "number"],
              [
                "Placement",
                "Centre",
                "select",
                "Top left|Top centre|Top right|Middle left|Centre|Middle right|Bottom left|Bottom centre|Bottom right",
              ],
            ],
          },
          {
            title: "Drawing",
            fields: [
              [
                "Colour",
                "Colour",
                "select",
                "Colour|Greyscale|Black and white",
              ],
              ["Hairlines", false, "check"],
            ],
          },
        ],
      },
    ],
    actions: ["Cancel", "OK"],
    sourceLabel: "publisher.rs:946",
    url: "https://github.com/acpvarchitects/BIMCraft/blob/43d993d48737bea4ae95c88ba87caec9ffdd2ff5/crates/ui-egui/src/publisher.rs#L946",
    revisionLabel: "Family Editor fork · 43d993d48",
  },
  {
    id: "publisher-settings-bcf",
    sourceId: "publisher-settings",
    title: "BCF Settings",
    context: "Publish · BCF",
    group: "Publish and print",
    source: "publisher.rs:946",
    layout: "form",
    summary:
      "Keep the selection count visible when the output describes a BCF topic.",
    pages: [
      {
        name: "Selection",
        sections: [
          {
            title: "Topic",
            text: "The topic is about the 2 elements selected.",
          },
        ],
      },
    ],
    actions: ["Cancel", "OK"],
    sourceLabel: "publisher.rs:946",
    url: "https://github.com/acpvarchitects/BIMCraft/blob/43d993d48737bea4ae95c88ba87caec9ffdd2ff5/crates/ui-egui/src/publisher.rs#L946",
    revisionLabel: "Family Editor fork · 43d993d48",
  },
  {
    id: "publisher-settings-plain",
    sourceId: "publisher-settings",
    title: "Format Settings",
    context: "Publish · format without options",
    group: "Publish and print",
    source: "publisher.rs:946",
    layout: "prompt",
    summary: "Use a small status window for formats that expose no options.",
    pages: [
      {
        name: "Overview",
        sections: [
          {
            title: "Format",
            text: "This format has no settings.",
          },
        ],
      },
    ],
    actions: ["Cancel", "OK"],
    sourceLabel: "publisher.rs:946",
    url: "https://github.com/acpvarchitects/BIMCraft/blob/43d993d48737bea4ae95c88ba87caec9ffdd2ff5/crates/ui-egui/src/publisher.rs#L946",
    revisionLabel: "Family Editor fork · 43d993d48",
  },
  {
    id: "asset-manager",
    sourceId: "asset-manager",
    title: "Asset Manager",
    context: "Manage project assets across library categories",
    group: "Project data",
    source: "upstream/crates/ui-egui/src/asset_manager.rs:152",
    revision: "upstream",
    layout: "table",
    summary:
      "Six asset tabs show counts; each row has a checkbox, asset swatch/name, and usage count, with selected-asset usage details alongside. Representative test fixture: Line Styles includes Site, used by a detail line; this is harness data, not a current project capture.",
    pages: [
      {
        name: "Assets",
        sections: [
          {
            title: "Asset categories",
            options: [
              "Materials",
              "Fill Types",
              "Fill Patterns",
              "Line Patterns",
              "Line Styles",
              "Pictures",
            ],
            selected: 0,
          },
          {
            title: "Project assets",
            columns: ["Select", "Preview", "Name", "Usage"],
            rows: [[false, "line-style sample", "Site", "used 1×"]],
            text: "Representative UI test fixture row on Line Styles; selecting it shows the detail line under Used by.",
          },
          {
            title: "Selected asset",
            fields: [
              ["Name", "Oak", "read"],
              ["GUID", "asset GUID", "read"],
            ],
            items: ["Used by: the fixture detail line"],
          },
          {
            title: "Import duplicates",
            options: ["Replace existing", "Rename incoming", "Keep existing"],
            selected: 0,
          },
        ],
      },
    ],
    actions: [
      "Import…",
      "Export {n} Checked…",
      "Export All…",
      "Delete {n}",
      "Close",
    ],
    variants: [
      "Delete checked assets or selected asset; refused while referenced",
      "category tabs: Materials, Fill Types, Fill Patterns, Line Patterns, Line Styles, Pictures",
    ],
    sourceLabel: "asset_manager.rs:152",
    url: "https://github.com/IPedrax/BIMCraft/blob/f902289cc037272254b51b834d9f81f97192520b/crates/ui-egui/src/asset_manager.rs#L152",
    revisionLabel: "Upstream main · f902289cc",
  },
  {
    id: "go-to-view",
    sourceId: "go-to-view",
    title: "Go To View",
    context: "Sketch a wall profile in a view looking at the wall",
    group: "Selection and editing",
    source: "upstream/crates/ui-egui/src/profile.rs:120",
    revision: "upstream",
    layout: "prompt",
    summary:
      "Choose a view in which to sketch the wall profile. Representative harness fixture from wall_shapes.rs offers Section 1 and {3D}; available choices depend on the wall and active view.",
    pages: [
      {
        name: "Choose view",
        sections: [
          {
            title: "Available views",
            options: ["Section 1", "{3D}"],
            selected: 0,
          },
        ],
      },
    ],
    actions: ["Cancel", "Open View"],
    variants: [
      "view names are fixture examples from the upstream wall_shapes test; runtime list varies with geometry and view",
    ],
    sourceLabel: "profile.rs:120",
    url: "https://github.com/IPedrax/BIMCraft/blob/f902289cc037272254b51b834d9f81f97192520b/crates/ui-egui/src/profile.rs#L120",
    revisionLabel: "Upstream main · f902289cc",
  },
  {
    id: "halftone-underlay",
    sourceId: "halftone-underlay",
    title: "Halftone/Underlay",
    context: "Set linked and underlay line fade",
    group: "Graphics and annotation",
    source: "upstream/crates/ui-egui/src/halftone.rs:27",
    revision: "upstream",
    layout: "form",
    summary:
      "Set a percentage fade and compare a live dark-to-light line sample; validation errors stay in the dialog.",
    pages: [
      {
        name: "Overview",
        sections: [
          {
            title: "Halftone",
            fields: [["Fade", "50 %", "number"]],
            items: [
              "Sample line: current ink and faded ink",
              "Controls underlay lines between view range bottom and view depth, halftone visibility graphics, and linked model lines/fills",
            ],
          },
        ],
      },
    ],
    actions: ["Apply", "Cancel", "OK"],
    variants: [],
    sourceLabel: "halftone.rs:27",
    url: "https://github.com/IPedrax/BIMCraft/blob/f902289cc037272254b51b834d9f81f97192520b/crates/ui-egui/src/halftone.rs#L27",
    revisionLabel: "Upstream main · f902289cc",
  },
  {
    id: "manage-links",
    sourceId: "manage-links",
    title: "Manage Links",
    context: "Reload, replace, unload, or add linked project files",
    group: "Project data",
    source: "upstream/crates/ui-egui/src/manage_links.rs:116",
    revision: "upstream",
    layout: "table",
    summary:
      "Seven file-type tabs share one five-column status table and selection-dependent file actions. Representative harness fixture links East from a temporary BIMCraft project: Loaded, two instances, absolute temporary path.",
    pages: [
      {
        name: "Links",
        sections: [
          {
            title: "File types",
            options: [
              "BIMCraft",
              "IFC",
              "CAD Formats",
              "PDFs",
              "Images",
              "Point Clouds",
              "3D Models",
            ],
            selected: 0,
          },
          {
            title: "Linked files",
            columns: ["Name", "Status", "Instances", "Saved Path", "Path Type"],
            rows: [
              [
                "East",
                "Loaded",
                "2",
                "temporary .bimc fixture path",
                "Absolute",
              ],
            ],
            selectable: true,
            text: "Representative data from upstream manage_links.rs UI test; path is temporary test output.",
          },
        ],
      },
    ],
    actions: ["Reload", "Reload From…", "Unload", "Add…", "Close"],
    variants: [
      "availability depends on selected file type and row status",
      "relative or absolute path type; full resolved path is a tooltip",
    ],
    sourceLabel: "manage_links.rs:116",
    url: "https://github.com/IPedrax/BIMCraft/blob/f902289cc037272254b51b834d9f81f97192520b/crates/ui-egui/src/manage_links.rs#L116",
    revisionLabel: "Upstream main · f902289cc",
  },
  {
    id: "pdf-page",
    sourceId: "pdf-page",
    title: "Import PDF",
    context: "Pick a page of a multi-page PDF to place or link",
    group: "Import and references",
    source: "upstream/crates/ui-egui/src/mesh.rs:174",
    revision: "upstream",
    layout: "navigator",
    summary:
      "The picker shows a PDF filename and page count with selectable thumbnail cards that preserve each page’s aspect ratio and display its paper dimensions; double-click confirms.",
    pages: [
      {
        name: "Pages",
        sections: [
          {
            title: "Page selection",
            text: "The PDF has {n} pages. Pick the one to place.",
            items: [
              "Thumbnail cards show page preview, page number, and paper size in millimetres",
              "One selected page is outlined",
            ],
          },
        ],
      },
    ],
    actions: ["Cancel", "OK"],
    variants: [
      "appears for a multipage PDF; one-page PDF proceeds directly",
      "double-click a thumbnail to accept",
    ],
    sourceLabel: "mesh.rs:174",
    url: "https://github.com/IPedrax/BIMCraft/blob/f902289cc037272254b51b834d9f81f97192520b/crates/ui-egui/src/mesh.rs#L174",
    revisionLabel: "Upstream main · f902289cc",
  },
  {
    id: "plugin-form",
    sourceId: "plugin-form",
    title: "{plugin form label}",
    context: "Fill a plugin command's declared inputs",
    group: "Extensions and collaboration",
    source: "upstream/crates/ui-egui/src/plugin_form.rs:263",
    revision: "upstream",
    layout: "form",
    summary:
      "Plugin-declared fields can be booleans, choices, model or library picks, numbers, lengths, text, or paths. Descriptions appear as help and errors stay inline.",
    pages: [
      {
        name: "Command inputs",
        sections: [
          {
            title: "Plugin fields",
            fields: [
              ["Required choice *", "Option A", "select", "Option A|Option B"],
              ["Level", "Level 1", "select"],
              ["Include detail", "true", "check"],
              ["Offset", "250 mm", "number"],
              ["Output name", "Schedule", "text"],
            ],
            text: "Tick the fields and run the plugin's command",
          },
        ],
      },
    ],
    actions: ["Cancel", "Run"],
    variants: [
      "title is form.label; field set and widgets are plugin-defined; Run disabled for an empty form",
    ],
    sourceLabel: "plugin_form.rs:263",
    url: "https://github.com/IPedrax/BIMCraft/blob/f902289cc037272254b51b834d9f81f97192520b/crates/ui-egui/src/plugin_form.rs#L263",
    revisionLabel: "Upstream main · f902289cc",
  },
  {
    id: "preset-editor",
    sourceId: "preset-editor",
    title: "Preset: {name}",
    context: "Edit one saved interface preset",
    group: "Project settings",
    source: "upstream/crates/ui-egui/src/presets.rs:386",
    revision: "upstream",
    layout: "form",
    summary:
      "Edit a preset's profile, scale, visible palettes, tab panels, and hidden tools; update from current layout or reset to the standard view.",
    pages: [
      {
        name: "Preset",
        sections: [
          {
            title: "Profile",
            options: ["BIMCraft", "Revit"],
            selected: 0,
          },
          {
            title: "Project scale",
            options: ["Metric", "Imperial"],
            selected: 0,
          },
          {
            title: "Palettes",
            items: ["Properties", "Project Browser", "Tools", "Assistant"],
          },
          {
            title: "Panels",
            items: [
              "Architecture: Build",
              "Structure: Reinforcement",
              "View: Graphics",
            ],
          },
          {
            title: "Tools",
            text: "Hidden tools are edited after Use",
          },
        ],
      },
    ],
    actions: [
      "Cancel",
      "OK",
      "Reset to Standard View",
      "Update from Current Layout",
    ],
    variants: ["dynamic preset name in title"],
    sourceLabel: "presets.rs:386",
    url: "https://github.com/IPedrax/BIMCraft/blob/f902289cc037272254b51b834d9f81f97192520b/crates/ui-egui/src/presets.rs#L386",
    revisionLabel: "Upstream main · f902289cc",
  },
  {
    id: "rebar-detail",
    sourceId: "rebar-detail",
    title: "Reinforcement Detail",
    context: "Create a beam or column reinforcement detail view/sheet",
    group: "Fabrication and structure",
    source: "upstream/crates/ui-egui/src/rebar_detail.rs:139",
    revision: "upstream",
    layout: "form",
    summary:
      "Configure section stations and scale, include an optional steel list, then place on no sheet, a new sheet, or an existing numbered sheet.",
    pages: [
      {
        name: "Detail",
        sections: [
          {
            title: "Members",
            text: "Selected beams and columns",
          },
          {
            title: "Detail settings",
            fields: [
              ["Stations", "", "text"],
              ["Scale 1 :", "20", "number"],
              ["Include the steel list", "true", "check"],
              [
                "Place on",
                "A new sheet",
                "select",
                "No sheet|A new sheet|Existing sheet",
              ],
            ],
            text: "Blank stations use beam stirrup zones or column foot, middle, and head; footing and floor take none.",
          },
        ],
      },
    ],
    actions: ["Make", "Close"],
    variants: ["sheet options list existing sheet numbers and names"],
    sourceLabel: "rebar_detail.rs:139",
    url: "https://github.com/IPedrax/BIMCraft/blob/f902289cc037272254b51b834d9f81f97192520b/crates/ui-egui/src/rebar_detail.rs#L139",
    revisionLabel: "Upstream main · f902289cc",
  },
  {
    id: "scale-how",
    sourceId: "scale-how",
    title: "Scale",
    context: "Choose percentage scaling or scale by a measured length",
    group: "Selection and editing",
    source: "upstream/crates/ui-egui/src/scale.rs:95",
    revision: "upstream",
    layout: "form",
    summary:
      "Choose percentage scaling or a two-point length workflow. Percentage mode validates the typed value inline; length mode continues with a pointer-anchored New length field.",
    pages: [
      {
        name: "Scale method",
        sections: [
          {
            title: "Method",
            options: ["By percentage", "By length between two points"],
            selected: 0,
          },
          {
            title: "Percentage",
            fields: [["Percentage", "100 %", "number"]],
            text: "For length mode, click a fixed point and a second point, then enter the target length.",
          },
        ],
      },
    ],
    actions: ["Cancel", "OK"],
    variants: [
      "length-entry stage is a transient anchored popup with New length and current length readout",
    ],
    sourceLabel: "scale.rs:95",
    url: "https://github.com/IPedrax/BIMCraft/blob/f902289cc037272254b51b834d9f81f97192520b/crates/ui-egui/src/scale.rs#L95",
    revisionLabel: "Upstream main · f902289cc",
  },
  {
    id: "standard-colors",
    sourceId: "standard-colors",
    title: "Standard Colors",
    context: "Create a material from a standard color collection",
    group: "Graphics and annotation",
    source: "upstream/crates/ui-egui/src/materials.rs:889",
    revision: "upstream",
    layout: "navigator",
    summary:
      "Choose a color collection, search its codes or names, inspect RGB swatches and source attribution, import a CSV collection, and create a material from the selected color.",
    pages: [
      {
        name: "Color collections",
        sections: [
          {
            title: "Collection",
            fields: [
              [
                "Collection",
                "RAL Classic",
                "select",
                "RAL Classic|BS 4800|Imported collection",
              ],
            ],
            tools: ["Import CSV…", "Remove"],
          },
          {
            title: "Search colors",
            fields: [["Search by code or name", "", "text"]],
            columns: ["Swatch", "Standard color code and name"],
            selectable: true,
            text: "RGB values approximate standard colors; collection source is shown.",
            items: [
              "Search results list a color swatch, standard color code, and name from the selected collection.",
            ],
          },
        ],
      },
    ],
    actions: ["Cancel", "Create Material"],
    variants: [
      "nested over the Materials dialog",
      "CSV import asks Collection Name and Source, then Import",
    ],
    sourceLabel: "materials.rs:889",
    url: "https://github.com/IPedrax/BIMCraft/blob/f902289cc037272254b51b834d9f81f97192520b/crates/ui-egui/src/materials.rs#L889",
    revisionLabel: "Upstream main · f902289cc",
  },
  {
    id: "view-range",
    sourceId: "view-range",
    title: "View Range: {view or count}",
    context:
      "Set the vertical cut and display range of one or more floor plans",
    group: "Graphics and annotation",
    source: "upstream/crates/ui-egui/src/viewrange.rs:246",
    revision: "upstream",
    layout: "form",
    summary:
      "Diagram-backed rows set each plane's level/base and offset. Template-controlled values are locked; validation errors appear inline.",
    pages: [
      {
        name: "View Range",
        sections: [
          {
            title: "Planes",
            columns: ["Plane", "Level", "Offset"],
            rows: [
              ["Top", "Level Above", "2300 mm"],
              ["Cut Plane", "Level Above", "1200 mm"],
              ["Bottom", "Associated Level", "0 mm"],
              ["View Depth", "Associated Level", "-150 mm"],
            ],
            selectable: false,
            items: ["Schematic section illustrates the planes"],
          },
          {
            title: "Template",
            text: "A view template, {name}, controls the view range.",
          },
        ],
      },
    ],
    actions: ["Cancel", "Apply", "OK"],
    variants: [
      "title names a single view or gives the count of plans",
      "if controlled by a view template, fields and Apply are disabled",
    ],
    sourceLabel: "viewrange.rs:246",
    url: "https://github.com/IPedrax/BIMCraft/blob/f902289cc037272254b51b834d9f81f97192520b/crates/ui-egui/src/viewrange.rs#L246",
    revisionLabel: "Upstream main · f902289cc",
  },
  {
    id: "find",
    sourceId: "find",
    title: "Find",
    context: "Search tools, commands, views, settings, and plugin commands",
    group: "Selection and editing",
    source: "upstream/crates/ui-egui/src/find.rs:117",
    revision: "upstream",
    layout: "navigator",
    summary:
      "A 460px foreground search surface opens from Ctrl+K or the title-bar Find button, lists up to 12 matching results with shortcut hints, and runs the first match on Enter or a clicked result.",
    pages: [
      {
        name: "Search",
        sections: [
          {
            title: "Query",
            fields: [["Find a tool, a view or a setting", "", "text"]],
          },
          {
            title: "Matches",
            items: [
              "Matching commands display their shortcut hints when available",
              "Views, 3D views, and loaded plugin commands can appear",
              "Nothing by that name appears when a nonempty query has no matches",
            ],
            text: "At most 12 results. On a family document, results are limited to its commands and views.",
          },
        ],
      },
    ],
    actions: [],
    variants: [
      "transient anchored egui::Area, not a modal dialog",
      "family context filters to family-document actions and its views",
      "query matches every whitespace-delimited word without case sensitivity",
      "Enter runs the first result; clicking runs that row; Escape or a click outside closes the surface",
    ],
    sourceLabel: "find.rs:117",
    url: "https://github.com/IPedrax/BIMCraft/blob/f902289cc037272254b51b834d9f81f97192520b/crates/ui-egui/src/find.rs#L117",
    revisionLabel: "Upstream main · f902289cc",
    kind: "transient",
  },
  {
    id: "scale-length-popup",
    sourceId: "scale-length-popup",
    title: "Scale · New length",
    context:
      "Enter target distance after choosing two points in the Scale tool",
    group: "Selection and editing",
    source: "upstream/crates/ui-egui/src/scale.rs:166",
    revision: "upstream",
    layout: "prompt",
    summary:
      "A compact pointer-anchored prompt shows a target-length field, a 4,000 mm current measurement from the Sample House plan, and any validation error; Enter or OK confirms.",
    pages: [
      {
        name: "New length",
        sections: [
          {
            title: "Target distance",
            fields: [["New length", "", "number"]],
            items: ["Now 4,000 mm"],
          },
        ],
      },
    ],
    actions: ["OK", "Cancel"],
    variants: [
      "appears after two points in By length between two points mode",
      "anchored near the pointer rather than centered",
      "Escape cancels",
      "4,000 mm is a representative measurement from the Sample House plan, not a claimed live measurement of picked points",
    ],
    sourceLabel: "scale.rs:166",
    url: "https://github.com/IPedrax/BIMCraft/blob/f902289cc037272254b51b834d9f81f97192520b/crates/ui-egui/src/scale.rs#L166",
    revisionLabel: "Upstream main · f902289cc",
    kind: "transient",
  },
];
