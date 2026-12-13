# Stato — famiglie adattive (branch `cld/adaptive-divided-surface`)

Aggiornato: 2026-12-14. PR [acpvarchitects/BIMCraft#159](https://github.com/acpvarchitects/BIMCraft/pull/159) verso
`followups/family-editor` (base `a6da675c0`); codice verificato a `b1b81a0b3`. Richieste di Cristiano del 2026-12-12 e del
2026-12-13. Tutto ciò che va confrontato con Revit è **da provare** da una persona.

## Fatto (con la prova)

1. **Superfici suddivise** (Divide Surface): facce laterali delle masse, griglie U/V, nodi con Z perpendicolare alla faccia;
   più facce di fila come una superficie sola. Punti adattivi sui nodi che seguono massa, livelli, griglia, gruppi.
   Prova: `crates/core/src/adaptive/divided_tests.rs`, `curved_tests.rs`.
2. **Pannelli curvi**: 4 punti deformati = superficie curva, non due triangoli; 6 e 9 punti con spline e loft.
   Prova: `smooth_tests.rs`, `spline_tests.rs`.
3. **Repeat** (il «propagate») anche per pannelli a 6 e 9 punti, curvi su massa tonda e torre ritorta. Prova: `curved_tests.rs`.
4. **Orients to**: le 6 di Revit + 3 nostre (Host z poi Instance, Host z poi Global, Host z con Y in salita); i punti nuovi
   usano Host. Prova: `orients_tests.rs`.
5. **Telaio + pannello**, due modi: loft tra sezioni agli angoli e sweep di profilo caricato (anche IPE 100). Prova: `frame_tests.rs`.
6. Pannelli pronti nella scheda Manage della famiglia (Six-Point, Nine-Point, Framed Panel Lofts/Sweep).
7. Tre revisioni a contesto pulito, ogni problema confermato da un verificatore: 21, poi 7 (+1 trovato da un controllo), poi
   10. Tutti corretti; 2 del primo giro sono costi ridotti, non tolti.
8. Su `b1b81a0b3`: `cargo fmt --check`, clippy con `-D warnings`, `cargo i18n check` e tutti i test passati: 5488 fuori dalla
   finestra, 2813 nella finestra, 90 `gpu::`/`retained::` a una thread; 0 falliti. Immagini demo rigenerate e guardate.
9. Build release: `Documents\BIMCraft-test\bimcraft.exe` (2026-12-14), aperto; poi `cargo clean`: circa 100 GB liberati
   (cargo: 44.020 file, 103 GiB), cartella `target` sparita.
10. `crates/ui-rune` (fuori dal workspace): aggiunto in `stand.rs` il campo nuovo del componente (`project_turn`). Non compilato
    qui (vuole la toolchain 1.99.1): lo compila la CI «Rune UI» della PR.

## Aperto (prossimo passo, in ordine)

0. Quarta revisione a contesto pulito sulle correzioni del terzo giro (3 revisori, ognuno con un verificatore): in corso.
1. Provare nel programma e confrontare con Revit (persona): superfici suddivise, Repeat, pannelli a 6 e 9 punti, Orients, telai.
2. Guardare la CI della PR #159, compresa «Rune UI». La PR non si collega all'app (il fork non è l'origin di questa cartella).
3. Review e merge su `followups/family-editor`: solo con ok esplicito di Cristiano.
4. Traduzioni delle nuove etichette: msgstr vuoti finché Emiliano non approva.

Limiti noti: solo facce laterali; niente pattern, rotazione o giustificazione della griglia; punti solo sui nodi; profili con
fori solo su percorsi chiusi; un loft tra spline con numeri di punti diversi può superare 256 campioni ed è rifiutato; durante
il replay di un'istanza, Place Instance mette la copia non ruotata.

## Domande in attesa (Cristiano)

- Griglia 10×10 e nodi spenti all'inizio vanno bene?
- Repeat fa componenti separati (Revit ne fa uno solo): va bene così?
- Orients to «by instance» (default di Revit): la teniamo o la togliamo? Per ora resta, ma i punti nuovi usano Host.
- Istanza specchiata: un punto sugli assi del progetto tiene X e Z e gira Y verso sud, come ogni punto di un'istanza
  specchiata. Va bene così? Da provare in Revit.
