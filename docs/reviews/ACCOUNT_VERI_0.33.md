# Gli account veri della 0.33 (fase 7)

Il criterio 5 della 1.0 ([`PROPOSTA_CRITERI_1_0.md`](PROPOSTA_CRITERI_1_0.md)): con un account reale, su GitHub
(anche con organizzazioni) e su GitLab.com, questi passi devono funzionare: *Test Connection*, il clone dalla lista,
l'elenco delle PR e delle MR con i filtri, il checkout, *Create Pull Request…* e lo stato della CI. Azure DevOps e
Bitbucket (Cloud e Data Center) vanno in *Preview* nell'app e nel README.

Prove del 15/12/2026, fase 7 del [piano della 0.33](PIANO_0_33.md), da `main` a `c66720b7`.

## Come si è provato

- **Dove**: nodo Linux, la build di debug della worktree della fase, nella finestra vera su Xvfb (`:99`,
  1280x820), guidata con clic e tasti XTest; le schermate sono in [`ACCOUNT_VERI_0.33_schermate/`](ACCOUNT_VERI_0.33_schermate/).
- **Impostazioni**: sempre `CTRLGIT_CONFIG_DIR` su una cartella dello scratchpad; mai le impostazioni vere.
- **Token**: digitati nel campo dell'app (mai su una riga di comando né in un file); il keychain usato è il Secret
  Service del nodo (voce `forge:<host>` del servizio *CtrlGit*), tolta alla fine. `config.json` non ha mai avuto un
  token (controllato).
- **GitHub**: un repository privato usa e getta, `ctrlgit-prova-account-033`, creato con `gh` sull'account di
  Matteo con il suo OK. Preparati con `gh`: quattro PR (aperta, bozza, chiusa, unita), gli status dei commit
  (`success`, `pending`) scritti con l'API, un workflow banale. GitHub Actions è bloccato dalla fatturazione: ogni run
  fallisce in pochi secondi senza passi, il che dà un check-run *failure* vero da vedere accanto agli status.
- **Due giri su GitHub**:
  1. come lo usa chi ha `gh`: `gh` autenticato e l'helper `gh auth git-credential` nella configurazione globale di
     git;
  2. come lo usa chi non ha `gh`: `CTRLGIT_CLI_PATH=` (nessuna CLI) e `GIT_CONFIG_GLOBAL` su un file senza helper;
     quindi git prende il token dall'account di CtrlGit e l'elenco delle PR passa dalla REST.

## GitHub

| Passo | Come | Esito |
| :--- | :--- | :--- |
| *Test Connection* | token incollato nella scheda GitHub, **Test Connection** | ✓ *Connected to GitHub.com as @MatteoDM*; badge *Configured*; con il keychain irraggiungibile (bus D-Bus isolato) la pagina dice *kept in memory for this session only* e funziona lo stesso |
| Clone dalla lista | *Clone a Repository…* → GitHub.com: 59 repository dell'account (anche quelli di cui è collaboratore), ricerca `prova-account` → 1 di 59, clone | ✓ con `gh`; ✓ senza `gh`, git prende il token di CtrlGit (nessun helper nel repository né nella configurazione globale); *Cancel clone* toglie la cartella a metà |
| Elenco PR e filtri | sezione PULL REQUESTS, caricata da sola all'apertura | ✓ *Open* 2 (la bozza compresa), *All* 4, *Merged* 1, *Closed* 1, *Drafts* spento nasconde la bozza ([schermata](ACCOUNT_VERI_0.33_schermate/github-filtri.png)); ✓ senza `gh`, dalla REST |
| Checkout | menu della PR #1 → *Check Out Pull Request #1*; senza `gh`, dialogo *Browse & Check Out Pull Requests…*, ricerca `#2`, **Check Out** | ✓ `gh pr checkout 1` → `feature/open` che segue `origin/feature/open`; ✓ senza `gh`: `git fetch origin refs/pull/2/head:refs/heads/pr-2`, `git checkout pr-2` |
| *Create Pull Request…* | branch locale non pubblicato, palette *Create Pull Request…* | ✓ titolo e descrizione dal commit, **Publish and Create**: `git push --set-upstream origin refs/heads/feature/from-ctrlgit:…`, poi *Created pull request #5*; ✓ di nuovo sullo stesso branch: *A pull request for these branches was already open: #5*; ✓ branch di due commit, **Draft**: titolo dal nome del branch, i due soggetti in elenco, *Created draft pull request #6* ([schermata](ACCOUNT_VERI_0.33_schermate/github-bozza-creata.png)) |
| Stato della CI | segni nel grafo e sulle PR, tooltip | ✓ la PR #1 ha ✗ con il tooltip *2 of 4 checks failed*: i due check-run del workflow, lo status *pending* e quello *success* ([schermata](ACCOUNT_VERI_0.33_schermate/github-ci-tooltip.png)); ✓ un branch senza workflow con uno status *pending* mostra ●, e dopo lo status *success* passa da solo a ✓ in meno di 25 s ([schermata](ACCOUNT_VERI_0.33_schermate/github-ci-passata.png)) |
| Organizzazioni | — | **non provate**: l'account di Matteo non ha organizzazioni (`gh api user/orgs` vuoto) e Matteo ha scelto di non crearne una (15/12/2026). Resta in roadmap |

## GitLab.com

Un progetto privato usa e getta di Matteo su GitLab.com, `test_ctrlgit`, con il suo OK. Il token è un **token di
progetto** (scope `api`) che Matteo ha creato per la prova, con scadenza al 14/01/2027 (non 7 giorni): va revocato a
mano. Tenuto in un file con permessi 600 dello scratchpad solo per preparare il progetto con l'API (`curl -K`, mai
sulla riga di comando), e digitato nel campo dell'app; mai in un file del repository o in un log (controllato:
`config.json` e i log dell'app non lo contengono). Preparati con l'API: quattro MR (!1 aperta, !2 bozza, !3 chiusa,
!4 unita) e gli status esterni dei commit (`success`, `running`, `failed`). `glab` non è installato sul nodo: tutto
passa dalla REST, e git prende il token di CtrlGit (nessun helper per gitlab.com).

| Passo | Come | Esito |
| :--- | :--- | :--- |
| *Test Connection* | token incollato nella scheda GitLab, **Test Connection** | ✓ *Connected to GitLab.com as @…* (il bot del token di progetto, con il nome del token) |
| Clone dalla lista | *Clone a Repository…* → GitLab.com | ✓ l'elenco ha l'unico progetto che il token vede; clone con il token di CtrlGit |
| Elenco MR e filtri | sezione MERGE REQUESTS, caricata da sola all'apertura | ✓ *Open* 2 (la bozza compresa), *All* 4, *Merged* 1, *Closed* 1, *Drafts* spento nasconde !2 ([schermata](ACCOUNT_VERI_0.33_schermate/gitlab-filtri.png)) |
| Checkout | menu della MR !1 → *Check Out Merge Request !1*; dialogo *GitLab Merge Requests* (dalla palette), ricerca `!2` | ✓ `git fetch origin refs/merge-requests/1/head:refs/heads/mr-1`, `git checkout mr-1`; ✓ la ricerca `!2` trova 1 di 6 |
| *Create Merge Request* | branch locale non pubblicato, palette *create merge request* (dopo la correzione qui sotto) | ✓ la finestra si chiama *Create Merge Request*; **Publish and Create**: `git push --set-upstream origin …`, poi *Created merge request !5* con titolo e descrizione dal commit (controllati con l'API); ✓ di nuovo sullo stesso branch: *A merge request for these branches was already open: !5*; ✓ branch di due commit, **Draft**: *Created draft merge request !6* ([schermata](ACCOUNT_VERI_0.33_schermate/gitlab-bozza-creata.png)), sul servizio `Draft: Feature/mr draft` con i due soggetti in elenco |
| Stato della CI | segni nel grafo e sulle MR, tooltip | ✓ !2 con lo status *failed* ha ✗; !1 con uno status *running* ha ● e il tooltip *CI: 1 of 1 check running* con la pipeline esterna ([schermata](ACCOUNT_VERI_0.33_schermate/gitlab-ci-tooltip.png)); dopo lo status *success* il commit passa da solo a ✓ ([schermata](ACCOUNT_VERI_0.33_schermate/gitlab-ci-passata.png)). GitLab riunisce gli status esterni di un ref in una pipeline: un check solo, com'è sul servizio |
| CLI `glab` | — | **non provata**: non installata; resta in roadmap |

**Difetto trovato e corretto.** Su GitLab la barra laterale e i menu dicono *Merge Requests*, ma la palette con
*create merge request* non trovava niente (i comandi si chiamano *Pull Request*, come vuole il glossario). Ora le
parole di ricerca di *Create Pull Request…*, *Browse & Check Out Pull Requests…*, *Refresh Pull Requests* e *Toggle
Pull Requests* hanno anche il nome di GitLab. Test:
`crates/ctrlgit-ui/src/modals/command_palette.rs::pr_create__the_palette_finds_it_by_gitlabs_name`.

## Azure DevOps e Bitbucket: *Preview*

Non provati con un account reale (decisione dell'08/12/2026: Matteo non ha account su quei servizi). L'app li
marca **Preview** dove si sceglie il servizio, con il significato nel tooltip:
- la colonna dei servizi della finestra del clone: Bitbucket.org, Bitbucket Data Center, Azure DevOps, Azure DevOps
  Server; nel loro modulo *Connect* la nota *Preview: CtrlGit has not been tried with a real … account yet. Cloning,
  pull requests and CI status may not work as described.* ([schermata](ACCOUNT_VERI_0.33_schermate/preview-clone.png));
- le schede Bitbucket e Azure DevOps di *Settings → Cloud & Forge Integrations*, con la stessa nota nella pagina;
- i tipi Bitbucket Data Center e Azure DevOps Server di *Self-hosted servers*, nella scelta per un server nuovo e in
  quella di un server già aggiunto, con la nota sotto ([schermata](ACCOUNT_VERI_0.33_schermate/preview-impostazioni.png)).

Il README lo dice nella sezione *Clone and Create on Your Hosting Accounts*, la guida in *Accounts in Settings*.
GitHub Enterprise e GitLab Self-Managed non sono marcati: la decisione dell'08/12/2026 mette in *Preview* solo Azure
DevOps e Bitbucket; restano nella voce di roadmap *Servizi mai provati con un account reale*.

Test: `crates/ctrlgit-core/src/hosting/tests.rs::account_connect__only_bitbucket_and_azure_devops_are_preview`,
`crates/ctrlgit-ui/src/app/e2e_tests/settings.rs::account_connect__e2e_bitbucket_and_azure_devops_say_preview_where_the_service_is_chosen`.

## Che cosa si è visto, oltre ai passi

- Il dialogo *Browse & Check Out Pull Requests…* scrive la data così come la dà il servizio
  (`updated 2026-12-15T12:42:26Z`, su GitLab anche con i millesimi), non come il resto dell'app. In roadmap.
- La finestra *Create Pull Request* non dice, prima di inviare, che per quel branch c'è già una PR aperta (la
  lista ce l'ha): lo dice solo la risposta del server, e bene, su tutti e due i servizi. In roadmap.
- Con un helper di credenziali dell'utente che si blocca (qui `gh auth git-credential` che aspettava un Secret Service
  su un bus isolato) il clone resta su *Connecting to the remote…* finché non si preme *Cancel clone*, che funziona.
  È il comportamento di git; non è un difetto di CtrlGit.

## Contro-revisione

Un revisore indipendente (subagente) ha letto il diff: nessun bloccante, un rilievo medio e otto minori.
- **Medio, corretto**: con *merge* nella palette le parole di ricerca nuove mettevano *Create Pull Request…* al
  secondo posto, sopra *Pull (Merge)* e gli strumenti di merge: una parte delle parole di ricerca stava solo sotto il
  titolo migliore. Ora sta sotto tutti i titoli trovati, come diceva il commento; il test controlla che ogni comando
  con *merge* nel titolo venga prima dei quattro delle pull request.
- **Corretti**: la nota di *Preview* è una costante, non un `format!` per fotogramma; nella finestra del clone il
  tooltip è sul segno, non su tutta la riga; in una finestra stretta il segno si toglie quando lascerebbe il nome
  troppo corto per distinguere i due Bitbucket e i due Azure DevOps (allora la nota è sulla riga); nelle Impostazioni
  il segno va a capo insieme al suo servizio; *Preview (service)* nel glossario, distinto dall'anteprima Markdown e
  da *Preview Merge and Rebase Conflicts*; il test della palette anche sulle schede di checkout, refresh e toggle; il
  test e2e cerca il segno a destra della scheda Azure DevOps invece dell'ultimo disegnato.
- **Lasciato**: `paint_preview_badge` ripete il disegno del chip di `chip_within` (riempimento, bordo, margini).
  Solo stile, nessun effetto visibile: non va in roadmap.
