# Revisioni e piani chiusi

L'archivio delle revisioni del codice, degli audit e dei piani di lavoro di CtrlGit. Sono
documenti chiusi: ogni punto è corretto, accettato con il motivo o rimandato. Le voci ancora
aperte sono state raccolte in [`docs/ROADMAP.md`](../ROADMAP.md), che è l'unico posto da
aggiornare.

Restano qui perché il codice e i test li citano (per esempio
`docs/reviews/GIT_SEMANTICS_AUDIT.md, 3` accanto al test di regressione di quel punto) e perché
spiegano perché il codice è fatto così.

| Documento | Data | Cosa contiene |
| :--- | :--- | :--- |
| [`CODEBASE_AUDIT_TODO.md`](CODEBASE_AUDIT_TODO.md) | 2026-10-26 | Bug interni di `ctrlgit-core` e `ctrlgit-ui` |
| [`GIT_SEMANTICS_AUDIT.md`](GIT_SEMANTICS_AUDIT.md) | 2026-10-27 | Dove CtrlGit faceva una cosa diversa da git e dalle GUI professionali: 26 punti, tutti corretti |
| [`UX_AUDIT.md`](UX_AUDIT.md) | 2026-10-27 | Diff, editor e cronologia dei file, con VS Code e GitKraken come riferimento |
| [`ANALISI_COMPARATIVA_COMPLETA.md`](ANALISI_COMPARATIVA_COMPLETA.md) | 2026-10-30 | Confronto con le altre GUI Git e piano MoSCoW (v0.11), tutto fatto |
| [`REVIEW_COMPLETA.md`](REVIEW_COMPLETA.md) | 2026-11-03 | Review funzionale nella finestra reale, sezione per sezione |
| [`VERIFICHE_MANUALI.md`](VERIFICHE_MANUALI.md) | 2026-11-03 | I passi per le verifiche dal vivo ancora da fare (l'elenco è nella roadmap) |
| [`PIANO_MERGE_TOOL.md`](PIANO_MERGE_TOOL.md) | 2026-11-05 | Merge tool al livello di GitKraken |
| [`PIANO_CODE_REVIEW.md`](PIANO_CODE_REVIEW.md) | 2026-11-07 | Piano della prima code review completa |
| [`CODE_REVIEW_2026-11.md`](CODE_REVIEW_2026-11.md) | 2026-11-07/10 | Prima code review completa (v0.14.0) |
| [`PIANO_CLONE_SSH_INIT.md`](PIANO_CLONE_SSH_INIT.md) | 2026-11-12 | Clone per provider, SSH e Init (v0.17.0) |
| [`CODE_REVIEW_2026-11-12.md`](CODE_REVIEW_2026-11-12.md) | 2026-11-12 | Seconda code review completa (v0.18.0) |
| [`UX_REVIEW_2026-11-14.md`](UX_REVIEW_2026-11-14.md) | 2026-11-14 | Revisione di usabilità: commit, dialoghi, finestra, sistema visivo |
| [`PIANO_BITBUCKET_PR_REPO_ENORMI.md`](PIANO_BITBUCKET_PR_REPO_ENORMI.md) | 2026-11-15 | Bitbucket nelle PR e nella CI, creare la PR nell'app, status in process sui repository enormi |
| [`CODE_REVIEW_2026-11-16.md`](CODE_REVIEW_2026-11-16.md) | 2026-11-16 | Terza review completa (v0.19–v0.21 e il lavoro non rilasciato): 8 alti, 38 medi, 40 bassi; percorsi dell'utente e passata avversaria. Fasi 0–8 corrette sul branch `review/2026-11-16`; aperte le verifiche su Windows (sezione 13) e B38; B20 nella roadmap |
| [`PIANO_UI_2026-11-17.md`](PIANO_UI_2026-11-17.md) | 2026-11-17 | 22 punti di interfaccia: sidebar Repositories, edit mode, switch, strumenti esterni, PR e AI configurabili, posizione e selezione del grafo, copia in Compare, anteprima Markdown con Mermaid, icone dei file; sette fasi, tutte fatte; le voci aperte nella roadmap |
| [`CODE_REVIEW_2026-11-18.md`](CODE_REVIEW_2026-11-18.md) | 2026-11-18 | Quarta review completa (le correzioni della terza, v0.22.0, il piano UI e la storia a pagine): 2 critici, 13 alti, 37 medi, 24 bassi; percorsi dell'utente, passata avversaria e finestra vera; test esplorativi in `CODE_REVIEW_2026-11-18_tests/`. Chiusa: fasi 1–12 del piano di correzione fatte sul branch `review/2026-11-18`, con le verifiche su Windows (W1, un nome di file che eseguiva comandi tramite un diff tool `.cmd`, corretto); nella roadmap le verifiche non fatte (antivirus aziendale, scala di Windows, Gestione credenziali, `gh` non autenticato), i casi non provati della storia a pagine e i punti aperti delle fasi 6 e 9–12 |
| [`PIANO_CORREZIONI_PICCOLE_2026-11-18.md`](PIANO_CORREZIONI_PICCOLE_2026-11-18.md) | 2026-11-18 | 16 voci piccole e certe della roadmap in quattro fasi: core (token nella traccia, portachiavi che non risponde, diff tool di git batch, cartelle `ctrlgit-no-hooks-*`), interfaccia, test instabili, suite Linux. Chiuso il 21/11/2026: tutti i punti fatti tranne il 14 (`inproc_setting`, causa non trovata) e un test del 13 non riprodotto, rimasti nella roadmap; suite nativa Linux 1882 passati, 0 falliti; il portachiavi che non risponde provato dal vivo su omarchy, con due resti all'avvio (finestra nera per 5 s, messaggio coperto) portati nella roadmap |
| [`REVISIONE_VISTA_GIT_2026-11-20.md`](REVISIONE_VISTA_GIT_2026-11-20.md) | 2026-11-20 | Dove la vista del working tree di CtrlGit e quella di git divergono (fsmonitor, untracked cache), azioni che escono con 0 senza effetto e perdite di dati: 5 perdite di dati non coperte dal caso 37 (Discard col Cestino, Remove Worktree, Update/Delete Submodule, Bisect), il checkout che esce con 0 a metà quando un file è in uso, la proposta di ignorare il monitor in CtrlGit; piano a fasi e checklist per Windows. Concluso il 21/11/2026: fasi 1–4 fatte (`7308dfc` CtrlGit ignora il monitor in tutti i suoi comandi, `cc64d36` l'untracked cache non fa più saltare lo stato e *Refresh Git's View*, `6b8a897` le azioni dicono quando git non ha fatto nulla, `8b36216` checkout, stash e sottomoduli lasciati a metà detti, `3645b71` il monitor non si propone più), fase 5 (passata su Windows, sul PC di sviluppo, 20/11) e fase 6 (i punti aperti) fatte; fase 7 (PC aziendale) chiusa senza passata per decisione di Matteo. Nella roadmap: la lettura in-process due volte più lenta di `git status` su Windows, da decidere con i numeri del PC aziendale |
| [`CODE_REVIEW_2026-11-25.md`](CODE_REVIEW_2026-11-25.md) | 2026-11-25 | Quinta review completa (`9cf1b61..78a153f`: v0.23.0, v0.24.0, v0.24.1 e il lavoro non rilasciato: vista di git, sottomoduli e annidati, force push, drop, hook visibili, animazione d'avvio, Markdown): 3 critici, 10 alti, 29 medi, 25 bassi, 14 di documentazione; percorsi dell'utente, passata avversaria mirata (Fable), finestra vera, benchmark; 124 test esplorativi in `CODE_REVIEW_2026-11-25_tests/` (il README dice dove è andato ognuno). Chiusa il 26/11/2026: fasi 1–10 del piano fatte (sicurezza, push, lavoro perso nei sottomoduli, *Undo Stash Apply*, hook, operazioni a metà e patch, dialoghi e tastiera, pannello dei sottomoduli, anteprima Markdown, documentazione); nella roadmap la passata su Windows (fase 11, W1–W8, mai fatta: scelta di Matteo), la vista File che segue i symlink (Alto), il repository embedded a un altro commit che manca dalla lista, i punti aperti delle fasi, la sua sezione 11 e le voci della sua sezione 4 ancora aperte |

Una nuova revisione va in questa cartella; le sue voci che restano aperte vanno nella roadmap.
L'unica eccezione è `GIT_SEMANTICS_AUDIT.md`, il registro dei casi in cui CtrlGit si è
allontanato da git: la skill `git-semantics` ci aggiunge ogni caso nuovo con la sua correzione.
