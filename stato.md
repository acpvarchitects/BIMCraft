# Stato — famiglie adattive (branch `cld/adaptive-divided-surface`)

Aggiornato: 2026-12-12 sera. Base: `followups/family-editor` (acpv) a `a6da675c0`. Lavoro interrotto per limite d'uso:
il commit su questo branch è un **lavoro in corso**, non pronto per la review.

## Fatto (con la prova)

1. **Pannello curvo** (punto 2): un pannello a 4 punti deformato è una superficie rigata su griglia 8×8, non due
   triangoli; piatto resta identico; l'estrusione tiene il lato della famiglia. Prova: `crates/core/src/adaptive/smooth_tests.rs`.
2. **Superfici suddivise** (punto 1): elemento `dividedsurface`, comando `divide_surface` (griglie U/V per numero o
   distanza), nodi con Z perpendicolare alla faccia verso l'esterno, punti adattivi sui nodi (`adaptive_place` → `hosts`)
   che seguono massa, livelli e griglia. Prova: `crates/core/src/adaptive/divided_tests.rs`.
3. **Repeat** (il "propagate" del punto 3): comando `repeat`, copie del pannello su tutta la griglia in un passo.
   Prova: 83/83 test `adaptive::` verdi il 2026-12-12 (immagine 3D della griglia e torre ritorta con 128 pannelli comprese).
4. Documentazione: `docs/areas/adaptive-families.md#divided-surfaces`, `massing.md`, `adaptive-revit-parity.md`,
   `status.md`, `ROADMAP.md`.

## Aperto, in ordine

1. Codice della finestra (`crates/ui-egui/src/divided.rs`, `orbit.rs`, `adaptive_place.rs`, `lib.rs`, `properties.rs`,
   `lang.rs`, `tests/divided_surfaces.rs`) scritto ma **mai compilato**: `cargo test -p bimcraft-ui-egui --lib divided`.
2. Non ancora eseguiti: le regole di copia (una massa copiata/specchiata/incollata porta le sue superfici; una superficie da
   sola no; una faccia si divide una volta) in `commands.rs` `duplicate`, `clipboard.rs`, `divided::check`, e i due ultimi
   test di `divided_tests.rs`.
3. Tutti i test del nucleo (sweep ostile), `cargo fmt --check`, clippy, `cargo i18n update` (solo nel checkout
   principale; msgstr vuoti finché Emiliano non approva le parole).
4. Revisione a contesto pulito del diff (avviata, interrotta dal limite d'uso: rifarla).
5. Build del programma, aprirlo con la torre ritorta (`BIMCRAFT_DIVIDED_DUMP`), poi `cargo clean`.
6. PR verso `followups/family-editor` sul fork. Bozza: nessuna ancora.

Limiti noti: solo facce laterali delle masse; niente pattern, rotazione o giustificazione della griglia; specchiare una
massa sul posto tiene i numeri dei nodi (contati dall'altro capo). Tutto **da provare** contro Revit.

## Domande in attesa (Cristiano)

- Griglia 10×10 e nodi spenti all'inizio vanno bene?
- Repeat fa componenti separati (Revit ne fa uno solo): va bene così?
