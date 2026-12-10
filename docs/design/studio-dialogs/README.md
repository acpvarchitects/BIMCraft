# BIMCraft Studio dialog review

Open `index.html` from the repository checkout in a desktop browser. The gallery runs offline without a server or build step. Links to the historical Rust sources open GitHub.

![Materials dialog in the Studio review](preview.png)

The native Studio changes apply a shared window frame, title icons, section headings and footer styling to the desktop dialogs. [Native implementation in PR #148](https://github.com/acpvarchitects/BIMCraft/pull/148)

The browser gallery illustrates proposed per-dialog layouts and interactions in 156 design states across 218 pages, including dedicated Materials and Family Types previews. Use the sidebar to search or filter. **Desktop size** opens the selected page in its own tab. Preview edits affect the demo only.

**Upstream workspace** compares the BIMCraft and Rev profiles on the synthetic Sample House model. The **Upstream** button on a dialog shows its native capture where available. The comparison images come from upstream revision `f902289cc`.

Edit `catalog.js` for dialog content, `gallery.css` for the shared layout, and `special/` for the dedicated Materials and Family Types previews. `upstream-materials.js` contains the interactive study of the upstream three-column Materials browser.
