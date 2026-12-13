# Stato — famiglie adattive (branch `cld/adaptive-divided-surface`)

Aggiornato: 2026-12-13 sera. Base: `followups/family-editor` (acpv) a `a6da675c0`. Richieste di Cristiano del 2026-12-12 e del
2026-12-13. Tutto ciò che va confrontato con Revit è **da provare** da una persona.

## Fatto (con la prova)

1. **Superfici suddivise** (Divide Surface): facce laterali delle masse, griglie U/V, nodi con Z perpendicolare alla faccia;
   più facce di fila come una superficie sola. Punti adattivi sui nodi che seguono massa, livelli, griglia, gruppi.
   Prova: `crates/core/src/adaptive/divided_tests.rs`, `curved_tests.rs`.
2. **Pannelli curvi**: 4 punti deformati = superficie curva, non due triangoli; 6 e 9 punti con spline e loft.
   Prova: `smooth_tests.rs`, `spline_tests.rs`.
3. **Repeat** (il «propagate») anche per pannelli a 6 e 9 punti, curvi su massa tonda e torre ritorta. Prova: `curved_tests.rs`.
4. **Orients to**: le 6 di Revit + 3 nostre (Host z poi Instance, Host z poi Global, Host z con Y in salita). Prova: `orients_tests.rs`.
5. **Telaio + pannello**, due modi: loft tra sezioni agli angoli e sweep di profilo caricato (anche IPE 100). Prova: `frame_tests.rs`.
6. Pannelli pronti nella scheda Manage della famiglia (Six-Point, Nine-Point, Framed Panel Lofts/Sweep).
7. Prima revisione a contesto pulito: 21 problemi confermati, 19 corretti, 2 costi ridotti. Dopo: fmt, clippy e tutti i test
   passati (core 4492, finestra 2810 + 55 gpu + 11 retained, a una thread come da regola). Immagini demo generate.
8. Seconda revisione (sulle correzioni): 7 problemi confermati, **corretti ma non ancora compilati** (4 agenti in parallelo),
   più 1 trovato dal controllo (altezze dei componenti adattivi nei piani), corretto da me. Documentazione aggiornata.

## Aperto (prossimo passo, in ordine)

1. Compilare e far passare i test delle correzioni del secondo giro: `cargo test -p bimcraft-core --lib adaptive`, poi
   `cargo test -p bimcraft-ui-egui --lib -- divided adaptive` (era in corso a fine sessione, log in scratchpad `t6.log`/`t7.log`).
2. `cargo fmt --check`, clippy, test completi in tre parti: workspace senza ui-egui; ui-egui senza `gpu::`/`retained::`;
   `gpu::` e `retained::` con `--test-threads=1`.
3. Build release, aprire il programma, `cargo clean` (riportare i GB liberati).
4. Commit finale, push su acpv, PR verso `followups/family-editor` (testo pronto nello scratchpad `pr-body.md`).
5. Traduzioni delle nuove etichette: msgstr vuoti finché Emiliano non approva.

Limiti noti: solo facce laterali; niente pattern né rotazione della griglia; punti solo sui nodi; profili con fori solo su
percorsi chiusi; loft tra spline con numeri di punti diversi può superare 256 campioni ed è rifiutato.

## Domande in attesa (Cristiano)

- Griglia 10×10 e nodi spenti all'inizio vanno bene?
- Repeat fa componenti separati (Revit ne fa uno solo): va bene così?
- Orients to «by instance» (default di Revit): la teniamo o la togliamo? Per ora resta, ma i punti nuovi usano Host.
