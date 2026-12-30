# Stato — Spline e Loft come in Revit (`cld/adaptive-spline-as-revit`, sopra `cld/adaptive-draw-curves`)

Aggiornato: 2026-12-30. Prova chiesta da Cristiano: dieci famiglie adattive di Revit, misurate in Revit 2024 e rifatte in BIMCraft
dalle sole misure (nessun file di Autodesk nel repository). Due differenze vere, corrette qui:
- **Spline Through Points** passava per i punti ma, con punti a distanze diverse, si scostava da Revit fino a 184 mm su 17 m: ora è la
  stessa curva (prove con i numeri di Revit in `spline_tests.rs`), e con lei i parametri dei punti appoggiati.
- **Loft** per tre o più profili di linee dritte andava dritto da uno all'altro: ora è liscio, coi profili distanziati e gli estremi come
  in Revit (misurato con tre e quattro profili). Un punto appoggiato a una faccia di un Loft così, già salvato, va riappoggiato.
Prova (`63c1cf88f`, 2026-12-30): 4.740 dei 4.742 (gli altri due, lentissimi in locale, a parte: uno la CI lo esegue solo su Linux) test del core passano, 145 `adaptive` della finestra, Clippy pulito. Confronto con Revit:
dieci famiglie tra 0 e 0,5% di volume e area (cerchi di 64 lati), traliccio curvo da 184 a 9 mm; 471 istanze in tre progetti uguali.
Due revisioni a contesto pulito: difetti corretti, tra cui un Loft di molti archi quasi uguali che si scostava di 300 mm.
**Formato:** resta 21, ma una famiglia già salvata con una spline o con un Loft di tre o più profili cambia forma. Nessuna parola nuova.
**In attesa di Emiliano:** va bene tenere il formato 21 e considerare la forma nuova una correzione? Non unire prima della risposta.
**Aperto (differenze trovate, non corrette):** le adattive non hanno parametri Reporting (una lunghezza letta dal modello, da cui ne
dipendono altre); uno Sweep gira la sezione lungo un tratto dritto per seguire la Z dei punti (3° sul traliccio provato), Revit no; un
punto appoggiato a una linea ha gli assi girati diversamente. Non misurato: come Revit chiude una spline. Tutto **da provare**.

---

# Stato — Circle, Center-ends Arc ed Ellipse nelle adattive (`cld/adaptive-draw-curves`, sopra `cld/adaptive-forms-panel` a `93f747d51`)

Aggiornato: 2026-12-30. I tre pulsanti grigi del pannello Draw ora disegnano (richiesta di Cristiano: continuare con ciò che manca
alle adattive). Cerchio ed ellisse stanno attorno a un punto, nel suo piano, e lo seguono; i raggi si scrivono in Properties e si
legano a un parametro con «=». L'arco passa per tre punti, quindi resta attaccato alle linee disegnate dai suoi estremi. Estrusione,
Patch, Loft, Sweep, Revolve e Swept Blend li prendono come profili; un punto si appoggia sulla curva vera.
Prova: 244 test `adaptive` del core e 19 di `adaptive_draw` nella finestra passano (2026-12-30); una revisione a contesto pulito ha trovato 13
difetti, corretti. Clippy pulito su `434ab05a8`; cataloghi aggiornati, nessuna traduzione persa.
**Formato:** resta 21, come per le spline: una versione precedente rifiuta una famiglia che ne contiene uno. Nessuna parola nuova.
**Aperto:** Spline, Pick Lines e Pick Faces restano grigi. Tutto **da provare** nel programma.

---

# Stato — il piazzamento segue la famiglia (`cld/placement-follows-family`, sopra #208, #209 e #210)

Aggiornato: 2026-12-29. Due difetti trovati nella revisione delle tre PR insieme, ciascuno con un test visto fallire prima:
- Scelta un'altra famiglia adattiva o un altro strumento a metà piazzamento, restava la scritta che chiede il punto dopo della famiglia di prima.
- Rinominata nel suo documento la famiglia che si sta piazzando, Load into Project passava a un'altra famiglia e perdeva i punti.

**Da provare** nel programma. Resta fuori: una rinomina fatta da un agente (non passa da `BimApp::exec`) a metà piazzamento.

---

# Stato — anteprima del piazzamento (`cld/placement-preview`, sopra #177)

Aggiornato: 2026-12-29. Prima del clic, il comando Component mostra in trasparenza il componente (o il prossimo punto adattivo e
la forma tirata fino al puntatore), in pianta e nel 3D. Ripreso da un altro agente di Cristiano (il PC remoto è fermo) e allineato a #177.
**Corretto dopo la revisione:** i punti cliccati seguono la famiglia per cui sono stati cliccati (cambio di tipo, annulla, famiglia
ricaricata); il cerchio di attesa non resta acceso passando al punto di un'altra istanza; nel 3D si calcola una volta sola dove punta
il mouse e non si disegna più l'anteprima dopo che il clic ha cambiato comando. Prova: cinque test nuovi in
`tests/adaptive_modelling.rs`, visti fallire prima. Una seconda revisione ha aggiunto: rinominare la famiglia non fa perdere i punti;
un punto cliccato su un nodo resta dov'è se la superficie suddivisa sparisce (due test, scritti insieme alla correzione).
**Aperto:** una famiglia adattiva pesante si ricalcola a ogni movimento del mouse (non misurato). Tutto **da provare** nel programma.

---

# Stato — Filter nelle famiglie adattive (`cld/adaptive-filter`, sopra `cld/adaptive-forms-panel` a `2f99165ad`)

Aggiornato: 2026-12-29 (ripreso da un altro agente di Cristiano, il PC remoto è fermo; base unita; una revisione a contesto pulito,
solo lettura, senza difetti nel filtro). Primo PR del piano «nelle adattive tutto ciò che hanno le famiglie normali» (richiesta di Cristiano).
**Fatto:** Filter sulla selezione della
vista di modellazione, con lo strumento Modify in mano: il pulsante Filter delle schede (da due selezionati), FF, l'imbuto
della barra di stato e Trova. Categorie come nell'ambiente concettuale di Revit: le forme, piene o vuote, sotto la categoria
della famiglia (Generic), le curve «Reference Lines», ogni punto «Reference Points». Delete sopra un dialogo aperto sulla
vista non cancella più la selezione sotto. Prova: `tests/adaptive_filter.rs` (2 test, falliti prima del codice e passati
dopo), il test nuovo in `family/select.rs`, i 110 test `filter`/`adaptive` della finestra, clippy e fmt.
**Corretto anche un difetto più vecchio:** nelle famiglie normali Filter non elencava le linee di modello e OK le toglieva dalla
selezione. Prova: `filter_lists_the_model_lines_selected_and_keeps_them`, visto fallire prima della correzione. Il 2026-12-29: 161 test
della finestra e 22 del nucleo scelti per nome.
**Parola nuova:** «Reference Points», approvata da Emiliano il 2026-12-29 (riferito in chat dal suo agente); nei cataloghi, da tradurre.
**Aperto:** superfici
suddivise, componenti annidati, quote e piani di riferimento non si selezionano ancora nella vista di modellazione; Select
Previous e Select by ID restano delle famiglie non adattive. Tutto **da provare** nel programma.

---

# Stato — il rifiuto sotto la barra delle opzioni (`cld/refusal-below-options-bar`, sopra #204, #206 e #207)

Aggiornato: 2026-12-29. In un documento di famiglia, con uno strumento di disegno in mano, il messaggio che dice perché Load into
Project è stato rifiutato finiva dietro la Options Bar. Ora sta sotto la barra, senza coprire il ViewCube, e risale quando la barra si chiude. Prova:
`a_refused_load_says_why_clear_of_the_options_bar_of_the_tool_in_hand`, visto fallire prima. **Da provare** nel programma.

---

# Stato — Load into Project (branch `cld/load-into-project`, sopra `ca310c1eb`)

Aggiornato: 2026-12-29. PR #206 sul fork, con le correzioni della seconda revisione e i lint di Rust 1.101.
**Fatto (`a695c1435`):** Load into Project porta davanti il progetto e comincia a piazzare la famiglia nuova; con «and Close»
chiude anche il documento; dove un clic non la piazza, la mostra nel Project Browser; un rifiuto si legge sopra la vista;
Save As dà alla famiglia il nome del file e il caricamento la aggiunge accanto a quella di partenza (deciso da Emiliano).
Dopo una revisione a contesto pulito (4 problemi confermati, corretti): Save, Save As e Favorites di una famiglia non del
progetto scrivono solo quella, anche se il progetto ne ha una con lo stesso nome; un rifiuto sparisce quando la famiglia è
corretta o salvata; annullare il caricamento chiude il piazzamento.
Dopo una seconda revisione (5 problemi, ognuno riprodotto con un test e corretto): si salva anche dove i materiali del progetto
usano campiture proprie o in un'altra lingua; il documento di una famiglia annidata non prende niente da quella del progetto con
lo stesso nome; l'ultima linea simbolica o famiglia annidata cancellata non torna nel file; un rifiuto resta se si lascia solo
il campo e sparisce appena corretto; annullare il cambio di nome del tipo che si sta piazzando non chiude il piazzamento.
Prova: `tests/family_load_into_project.rs` (30 test); 943 test della finestra passati, scelti per nome; clippy e fmt puliti.
**Aperto:** **da provare** nel programma; tutta la suite del workspace non rifatta; Make Family Adaptive lascia nella famiglia
la scatola di partenza, che resta all'origine del progetto (trovato, non corretto).

---

# Stato — pannello Draw delle adattive, PR1 (`cld/adaptive-draw-shapes`, sopra `cld/adaptive-forms-panel` a `ca310c1eb`)

Aggiornato: 2026-12-24. Richiesta di Cristiano: gli strumenti grigi del pannello Draw delle adattive devono essere gli stessi
comandi della famiglia generica.

**Ripreso il 2026-12-28** su `vp/cld-adaptive-draw-shapes`, sopra `cld/options-chip-shift`: Radius spuntato dopo il clic sul
centro ora lascia quel clic e richiede il centro (prima suggerimento e anteprima non dicevano ciò che il clic faceva).

**Fatto:** Rectangle, Inscribed Polygon e Spline Through Points accesi nel pannello Draw, con
pulsanti, icone, suggerimenti, richieste nella barra di stato e campi Sides/Radius del progetto (2 lati diventano un
triangolo, come nel progetto). Rettangolo e poligono fanno un punto per angolo e una linea da un angolo al successivo, un
loop chiuso per le forme; sul piano di un punto gli angoli sono ospitati su quel piano e lo seguono; un punto cliccato sul
piano diventa l'angolo; tutto o niente; un Undo toglie tutta la forma; Make Adaptive prende gli angoli su Ref. Level e
rifiuta quelli ospitati. Prova: `crates/core/src/adaptive/draw_tests.rs` e `crates/ui-egui/src/tests/adaptive_draw.rs`.
Nessuna parola nuova nei cataloghi.
**Aperto:** Circle, Center-ends Arc, Spline, Ellipse, Pick Lines, Pick Faces ancora grigi (PR successive del piano). Il
suggerimento «Not in BIMCraft yet» dei pulsanti grigi non compare (egui non mostra il suggerimento di un pulsante
disattivato): difetto più vecchio, da decidere. Tutto **da provare** nel programma; chiudere Spline Through Points sul
primo punto è una scelta nostra, da confrontare con Revit.

---

# Stato — forme separate (`cld/adaptive-form-tools`, PR #173 sopra #159; i pulsanti su `cld/adaptive-forms-panel`)

Aggiornato: 2026-12-29. Richiesta di Cristiano del 2026-12-22: un metodo per ogni forma invece del solo Create Form.

**Allineato il 2026-12-29** (un altro agente di Cristiano, il PC remoto è fermo): dentro `cld/adaptive-divided-surface` con #181, #186, i lint
Rust 1.101 e tre correzioni di test. Dopo la revisione delle unioni, corretto Tab nell'editor adattivo: unisce le linee dove le unisce una
forma (0,01 mm, prima 1 mm) e le prende nell'ordine in cui sono disegnate. Prova: due test nuovi visti fallire prima; 362 test del nucleo e
395 della finestra scelti per nome. Un test delle nuvole di punti (`save_as_offers_to_move_or_copy…`) fallisce a volte con il PC
carico, da solo passa. **In attesa di Cristiano:** unire #204, #206 e #207; provare la build.

**Fatto nel nucleo (#173):** curve unite in catene (le 4 linee separate ora fanno un loop chiuso), Extrusion, Patch, Loft,
Sweep con sezione disegnata, Revolve; Create Form usa le catene e i valori del tipo. Prova: `adaptive/chain_tests.rs`,
`section_tests.rs`, `revolve_tests.rs`. Due revisioni a contesto pulito: 5 + 3 problemi confermati, corretti.
**Fatto sopra (`cld/adaptive-forms-panel`):** Swept Blend (da 2 a 16 sezioni chiuse lungo un binario, ognuna dove è
disegnata) e i pulsanti separati nell'editor delle adattive (pannello Forms: Extrusion, Patch, Loft, Sweep, Revolve, Swept
Blend; Void Forms), con Finish e Cancel nella scheda «Modify | Lines». Prova: `adaptive/blend_tests.rs`,
`tests/adaptive_modelling.rs`; 202 test adattivi del nucleo, 93 della finestra, la prova dei comandi ostili, clippy e fmt
passati in locale. Revisione a contesto pulito con verificatori: 18 problemi confermati (4 gravi), tutti corretti con test.
**Aperto:** parole nuove da far approvare a Emiliano (msgstr vuoti); Rune (fuori dal workspace, già rotto sulla base)
chiama ancora `create_form` senza i valori del tipo. Tutto **da provare** nel programma.
**Dopo (idea di Cristiano del 2026-12-22, oltre Revit):** sweep su due binari (come lo Sweep2 di Rhino), anche con più
sezioni; per la Swept Blend, sezioni aperte (superfici) e passaggio morbido tra le sezioni.
**Direzione (idea di Cristiano del 2026-12-22):** un sistema unico per famiglie normali e adattive. Una famiglia normale è
come un'adattiva con un solo sistema di riferimento (l'inserimento). Passi: stessi nomi delle facce (le facce delle masse si
allineano a `FormFace` di `family/faces.rs`), stesse ricette delle forme (le adattive passano dal motore delle forme delle
normali, allargato alle curve 3D), stessi punti (piani e linee di riferimento come sistemi di riferimento nel grafo dei
punti), un editor solo. Le famiglie esistenti restano identiche. Prima una nota di progetto con l'ok di Emiliano: scritta e
rivista, `docs/unified-families-plan.md`, PR #175 sul fork, postata nella stanza il 2026-12-23 (#fd905687) con 22 domande
sì/no per Emiliano. **In attesa:** le sue risposte.
**PC:** tre schermate blu il 2026-12-22 dalla scheda NVIDIA (non dalle compilazioni; probabilmente i due schermi della
sessione remota: con uno solo, nessun problema dal 2026-12-22 sera). Dal 2026-12-23, su richiesta di Cristiano, compilazioni
di nuovo più veloci: due alla volta, `-j 10`.

---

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
6b. **Proprietà con più elementi selezionati** (richiesta del 2026-12-14): si vedono le righe del primo, e un valore
    cambiato va a tutti quelli che hanno la stessa riga, come in Revit (tipo di punto, offset e rotazioni, Orients to,
    Constrained, posizione lungo la linea, visibilità, materiale, «=», Delete). Nome, numero, host e posizione restano di
    ciascuno; una riga legata a un parametro su un altro punto resta legata. Prova: `tests/adaptive_modelling.rs`
    (`a_value_typed_with_several_points_selected…` e altri quattro).
6c. **Niente pannello Tools del progetto nell'editor di famiglie** (richiesta del 2026-12-14): i suoi pulsanti agivano sul
    progetto nascosto dietro la famiglia (strumenti, selezione, comandi; un Delete poteva cancellare elementi del progetto).
    Ora non viene montato, né agganciato né flottante, e torna chiudendo la famiglia. Prova:
    `tests/family_document.rs` (`a_family_document_has_no_tools_palette…`, fallisce senza la modifica).
    Con la vista più larga sono venuti fuori due difetti più vecchi della PR, ora corretti: cancellando una forma lontana la
    pianta si ri-inquadrava da sola (ora si controlla l'ingombro vero della famiglia e dei simboli di prospetto,
    `Staged::shows`, non un nuovo adattamento); in un prospetto il disegno saltava di lato quando la famiglia cambiava sul
    lato sinistro (ora l'inquadratura segue l'origine del prospetto, non durante un trascinamento, e Previous Pan/Zoom
    ricorda dov'era l'origine; un ultimo controllo ha trovato un salto al rilascio se la finestra si ridimensiona durante
    un trascinamento, corretto con un test); una fine trascinata e allineata a un'altra si fermava
    a 450,000001 invece di 450 (ora si scrive dal valore di partenza, non a passi arrotondati). Prova: `family_drag_move.rs`,
    `family_handle_snap.rs`, `family/views.rs` (i test di finestra falliscono senza le correzioni).
7. Quattro revisioni a contesto pulito, ogni problema confermato da un verificatore: 21, poi 7 (+1 trovato da un controllo),
   poi 10, poi 6. Tutti corretti; 2 del primo giro sono costi ridotti, non tolti. Il quarto giro ha corretto anche due errori
   più vecchi della PR: Replay Instance su un'istanza senza punti propri (ora la mostra come il progetto) e le quote in pianta
   di una famiglia con l'origine rialzata o di un componente inclinato (ora non spariscono dalla pianta). Un controllo delle
   correzioni del quarto giro (2 verificatori) ne ha trovati altri 5, corretti: il più importante, anche questo più vecchio
   della PR, è Apply to Instance dopo un Replay, che spostava tutte le altre copie della famiglia senza punti propri.
   Altri tre controlli (2 revisori + 2 verificatori ciascuno) su Replay e Apply to Instance: 5, 9 e 6 problemi confermati,
   corretti con un test ciascuno: Apply dopo che l'istanza è stata cancellata; punti rinumerati durante un Replay; punti e
   maniglie trascinati, spostati, ruotati o copiati durante un Replay (ora cambiano solo l'istanza); un punto spostato via
   da un nodo ora si stacca dal nodo (prima ci tornava). Tolto un tentativo di far seguire i punti alle copie con punti
   propri quando la famiglia li rinumera: non c'è un modo sicuro di riconoscere «gli stessi punti».
   Controllo finale: 4 problemi (copia su istanza ruotata, nodo perso ruotando, Copy durante un Replay, annulla dopo
   Replay), corretti. Revisione delle Proprietà multiple: 6 + 3 problemi confermati, poi un ricontrollo con 2 nuovi
   (offset applicato due volte alla copia di una maniglia, Orients to tra punto e maniglia), tutti corretti con test.
   Apply to Instance ora riconosce l'istanza dal GUID, non dal numero.
8. Sul commit finale (sha nella PR): `cargo fmt --check`, clippy con `-D warnings`, `cargo i18n check` e tutti i test
   passati: 5501 fuori dalla finestra, 2832 nella finestra, 90 `gpu::`/`retained::` a una thread; 0 falliti. Una volta
   la suite della finestra si è fermata con un accesso di memoria non valido (0xc0000005) mentre giravano test 3D che la
   PR non tocca: rifatti da soli e poi tutta la suite, passano. Dopo l'ultima correzione rifatti i 740 test `family_`.
9. Build release: `Documents\BIMCraft-test\bimcraft.exe` (2026-12-14, rifatta dopo le ultime correzioni), aperto; poi
   `cargo clean`: 60,1 GB liberati, cartella `target` sparita. L'antivirus ha bloccato un programmino di compilazione
   (`crossbeam-epoch`, «Access is denied»): con `CARGO_PROFILE_RELEASE_BUILD_OVERRIDE_DEBUG=true` la build passa.
10. `crates/ui-rune` (fuori dal workspace, non distribuito) non compila già sul branch di partenza: la CI «Rune UI» su
    `afe311b9f` ha trovato 31 errori, dalle modifiche dell'editor di famiglie (`pinned`, nuovi tipi di parametro, linee di
    modello, `face_paint`/`void_cuts`). Questa PR non tocca più Rune (tolta la riga aggiunta a `stand.rs`), così la sua
    CI non gira sulla PR.

## Aperto (prossimo passo, in ordine)

1. Provare nel programma e confrontare con Revit (persona): superfici suddivise, Repeat, pannelli a 6 e 9 punti, Orients, telai.
2. Guardare la CI della PR #159, compresa «Rune UI». La PR non si collega all'app (il fork non è l'origin di questa cartella).
3. Review e merge su `followups/family-editor`: solo con ok esplicito di Cristiano.
4. Traduzioni delle nuove etichette: msgstr vuoti finché Emiliano non approva.
5. Rimettere `crates/ui-rune` in pari con il core di `followups/family-editor`: lavoro a parte, fuori da questa PR.
6. Altri pannelli del progetto nell'editor di famiglie (Scripts, Renovation, Assistant): controllare se anche loro agiscono
   sul progetto nascosto.

Limiti noti: solo facce laterali; niente pattern, rotazione o giustificazione della griglia; punti solo sui nodi; profili con
fori solo su percorsi chiusi; un loft tra spline con numeri di punti diversi può superare 256 campioni ed è rifiutato; durante
il replay di un'istanza, Place Instance mette la copia non ruotata; rinumerare i punti di una famiglia cambia la forma delle
copie con punti propri (restano per numero, come in Revit); un punto disegnato dopo averne cancellato un altro nella stessa
sessione può prenderne il nome e, con Apply to Instance, la posizione di prova.

## Domande in attesa (Cristiano)

- Agorà, chat Heritage Parts: c'è una richiesta del 2026-11-30 (#960fc917) di rivedere tutto il piano Heritage Parts dal
  tuo punto di vista. Per ora non risposto («per ora non fare nulla»). Vuoi che la faccia?

- Rinumerare i punti di una famiglia: le copie con punti propri restano per numero, come Revit (la forma può cambiare). Va bene?

- Griglia 10×10 e nodi spenti all'inizio vanno bene?
- Repeat fa componenti separati (Revit ne fa uno solo): va bene così?
- Orients to «by instance» (default di Revit): la teniamo o la togliamo? Per ora resta, ma i punti nuovi usano Host.
- Istanza specchiata: un punto sugli assi del progetto tiene X e Z e gira Y verso sud, come ogni punto di un'istanza
  specchiata. Va bene così? Da provare in Revit.
