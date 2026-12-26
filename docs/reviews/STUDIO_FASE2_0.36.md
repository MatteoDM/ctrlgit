# Studio della fase 2 della 0.36: un'azione interrotta a metà

Stato: deciso da Matteo il 25/12/2026, **sì ai quattro consigli** ([in fondo](#le-domande-per-matteo)); **fatta** lo stesso giorno, tutti e sette i passi ([com'è andata](#comè-andata)). È la fase 2 del [piano per radici](PIANO_PER_RADICI.md);
le schede dei difetti sono nella [caccia](CACCIA_PERDITE_DATI_0.35.md). Codice letto e provato su `702190f6`. Una contro-revisione indipendente ha provato a smentirlo: ciò che ha trovato è
già corretto qui (vedi [in fondo](#che-cosa-ha-cambiato-la-contro-revisione)).

## In una pagina

**Il problema.** Un pull, un rebase o un salvataggio che si fermano a metà possono portare via le modifiche dai file, e CtrlGit non dice dove sono.
In qualche caso non sono più da nessuna parte.

**Che cosa ho trovato.** I 27 difetti distinti della fase ci sono ancora tutti. Due sono chiusi per metà dalla 0.35: *Abort* di un rebase mai
partito ora funziona (CANCEL-1), e la strada descritta per MERGEPULL-1 è rifiutata prima. Ne ho trovato uno nuovo.

| Causa | In parole semplici | Si perde? |
| :--- | :--- | :--- |
| **A. L'autostash nascosto** | prima di un pull git mette da parte le modifiche in un posto che nessuna lista mostra; se si ferma, restano lì | no, ma non è detto dove sono |
| **B. Il rebase tagliato dentro un commit** | dopo *Cancel*, *Continue* salta quel commit e dice «completato» | il commit resta solo nel *Reflog* |
| **C. CtrlGit scrive sopra il file** | con il disco pieno il file di prima è già tagliato | sì |
| **D. Git cancella il file prima di riscriverlo** | se la scrittura fallisce, le modifiche di quel file non ci sono più | sì |
| **E. Il messaggio ripete solo l'errore** | non dice che cosa è già cambiato | quasi mai: il lavoro è in uno stash o nel Cestino |
| **F. Il recupero che non funziona** | *Find dropped stashes* si arrende per un riferimento rotto; la pulizia LFS cancella ciò che un pull fermo ha messo da parte | sì |

**La proposta: sette passi**, ognuno utile da solo e con il suo commit.

| Passo | Che cosa cambia per chi usa CtrlGit | Taglia |
| :--- | :--- | :--- |
| 1 | *Find dropped stashes* mostra ciò che trova; la pulizia LFS aspetta | S |
| 2 | Dopo un pull, un merge o un rebase fallito le modifiche tornano nei file, o sono nella lista degli stash e il messaggio lo dice | M |
| 3 | *Continue* dopo un *Cancel* riapplica il commit rimasto a metà, o si spegne se non può farlo senza rischi | M |
| 4 | Un salvataggio o un'esportazione falliti lasciano il file com'era | M |
| 5 | *Discard Hunk*, *Apply Patch* e *Apply This File from Stash* falliti rimettono i file com'erano | M |
| 6 | I messaggi dicono che cosa è già cambiato; *Put Back* funziona anche per un ramo nuovo e per *Reset Local* | M–L |
| 7 | Sei difetti piccoli e separati, quattro solo di Windows o di *Cancel* | S–M |

In tutto è una fase **L**. I passi 1–5 chiudono i difetti medi in cui il lavoro si perde o sparisce. Fuori restano due bassi che perdono solo a Cestino spento (BIGREPO-8, LFS-3).
Il 7 è il primo a cui rinunciare.

**Due cose che cambiano rispetto al piano.** Scrivere il file accanto e rinominarlo, come proponeva la caccia, su Windows **peggiora** ciò che oggi funziona
(provato, causa C). E metà delle «scritture fallite» non sono di CtrlGit ma di git: serve un altro rimedio (causa D).

**Le domande per Matteo** sono quattro, [in fondo](#le-domande-per-matteo).

## Difetto per difetto

*Provato*: rifatto su `702190f6`. *W*: sul nodo Windows. *Letto*: solo nel codice.

| Difetto | C'è ancora? | Causa | Come lo so |
| :--- | :--- | :---: | :--- |
| STASHAPPLY-1 | sì | F | provato nella finestra; con git da solo in 4 versioni |
| LFS-1 | sì | F, A | provato nella finestra con il vero git-lfs |
| MERGEPULL-2, FORGEHOOKS-2 (lo stesso) | sì | A | provato nella finestra: filtro che fallisce, *Cancel*, hook. File tenuto aperto: provato W con lo stesso comando git, non dalla finestra |
| MERGEPULL-1 | in parte | A | la strada della scheda è chiusa (provato). Resta se *Abort* incontra un file che non si può sostituire o un lock: provato |
| CANCEL-1 | in parte | A | *Abort* ora finisce il rebase e mette le modifiche nello stash (provato). Prima di *Abort* nessuno dice dove sono |
| REBASE-2, CANCEL-2 (lo stesso) | sì | B | provato nella finestra; con git da solo in 5 versioni |
| EDITOR-3 | sì | C | provato nella finestra, disco piccolo e separato |
| CONFLICT-7 | sì | C | provato (core), idem |
| STAGELINES-7 | sì | D | provato (core), filtro obbligatorio che fallisce |
| PICKAPPLY-3 | sì | D | provato (core); W con git da solo |
| RESTOREFILE-7 | sì | D, E | provato (core), disco pieno |
| DISCARD-6 | sì | E | provato (core) |
| FORGEHOOKS-4 | sì | E | provato nella finestra |
| SCIMMIA2-2 | sì | E | provato nella finestra |
| USCITE-5 | sì | E | provato nella finestra: *Put Back* e *Finish*, ramo nuovo e *Reset Local* |
| *Bassi*: EDITOR-5, EDITOR-6 | sì | C | provati (core); il `.gitignore` di EDITOR-6 è letto |
| BIGREPO-8, LFS-3 | sì | D | provati (core), LFS con il server spento |
| RESTOREFILE-9, SUBMODULE-7, FORGEHOOKS-9, OPERATION-11 | sì | E | provati; SUBMODULE-7 e OPERATION-11 nella finestra |
| RESET-8 | sì | E | a) provato; b) letto |
| BIGREPO-5 | sì | a sé | provato (core) |
| WINDOWS-5, STASHAPPLY-W1 | sì | a sé | provati W |

**Nuovo, STUDIO-1.** Se *Cancel* arriva mentre git sta ancora portando i file alla base del rebase, *Continue Rebase* risponde *completed* ma il ramo è
rimasto dov'era: non è sopra il ramo nuovo. Niente si perde, ma l'esito è falso. Provato; git fa lo stesso in 4 versioni. Causa B.

**Visto leggendo, STUDIO-2.** Anche *Untrack* di Git LFS riscrive `.gitattributes` sopra l'originale (`ops/lfs.rs:483`). Causa C, non provato.

## Le ipotesi di partenza

| Ipotesi | Esito |
| :--- | :--- |
| a) l'autostash nascosto | confermata: è la causa A, e la più probabile su Windows |
| b) i file scritti sopra l'originale | a metà: vale per l'editor, il merge tool e le esportazioni. Per *Discard Hunk*, *Apply Patch* e il file da uno stash scrive git |
| c) git fallisce e il messaggio non dice che cosa ha cambiato | confermata come effetto comune, non come causa unica: rimedi diversi (causa E) |
| d) il rebase fermato che salta un commit | confermata, con un secondo caso (STUDIO-1) |
| e) *Find dropped stashes* | confermata: basta non buttare ciò che git ha già trovato |
| f) LFS-1 | confermata: nasce dalla causa A, ma si chiude da sola in poche righe |

## Causa A: l'autostash nascosto

**Che cosa fa git.** `git pull --autostash` e `git merge --autostash` tengono le modifiche in `MERGE_AUTOSTASH`, un rebase in `rebase-merge/autostash`.
Nessuno dei due è nella lista degli stash. Git li rimette alla fine. Se il merge si ferma **senza** cominciare davvero (file tenuto aperto, filtro che
fallisce, *Cancel*), nessuno li rimette: `MERGE_AUTOSTASH` resta, e con git 2.44, 2.45 e 2.56 ogni pull successivo con modifiche fallisce con *cannot lock ref*
(provato).

Un *Abort* che git rifiuta toglie `MERGE_AUTOSTASH` **prima** di accorgersi che non può finire. Il secondo *Abort* riesce e le modifiche non tornano più.

**Il meccanismo.** Una funzione sola, usata da pull, merge, fast-forward e rebase di CtrlGit:
1. **Prima** di un pull o di un merge guarda se `MERGE_AUTOSTASH` c'è già. Se sì rifiuta e offre di metterlo nella lista. Serve perché con git 2.35–2.43 un secondo pull fallito
   lo **sovrascrive**, e le prime modifiche restano solo fra gli oggetti persi (provato). E così ciò che si trova dopo è di certo dell'azione appena fallita.
2. **Dopo** un errore, un merge mai cominciato: `git merge --quit`. È il comando con cui git stesso mette l'autostash nella lista. Provato uguale in 2.35, 2.39, 2.42, 2.45
   e 2.56, anche senza un merge in corso e in un worktree collegato. Per un rebase mai partito c'è già `git rebase --quit` (`end_half_made_rebase`).
3. Se i file tracciati sono come l'ultimo commit, applica quello stash con la funzione che c'è (`pop_autostash_id`). Altrimenti lo lascia nella lista.
4. Un *Abort* rifiutato: l'identificativo è letto prima, e se git l'ha tolto è rimesso con `git update-ref`. L'*Abort* dopo rimette le modifiche (provato in 5 versioni).
5. Aprendo un repository, un autostash nascosto senza operazione in corso è detto. Così si copre *Quit now* e un arresto di CtrlGit.

**Che cosa vede l'utente**
- *Pull failed: … Your uncommitted changes are back in the files.* Se git aveva già creato file nuovi, la frase li nomina: *2 new files Git had written are still there ('n1.txt', 'n2.txt'):
  discard them before you pull again.* Altrimenti il pull dopo è rifiutato proprio per quei file (provato).
- *Pull failed: … Your uncommitted changes are in the stash (its 'autostash' entry): discard what is left in the files, then apply it to have them back.*
- *Pulled, but the post-merge hook was stopped. …* quando il ramo è già avanzato: oggi si legge *Pull cancelled* (provato).
- *Could not abort merge: … Your changes from before the pull are still set aside: they come back when the merge ends.*
- Aprendo, o prima di un altro pull: *A pull or a merge was stopped here and your uncommitted changes are set aside, in no list.* con il pulsante *Put Them in the Stash List*.

**Un prototipo** (24 righe, fuori dal repository) chiude i tre casi del pull: con filtro e *Cancel* le modifiche tornano nei file, con il file bloccato vanno
nella lista. Il controllo **prima** del pull non è nel prototipo.

**Scartato**: lasciare tutto a git e dire solo «usa *Find dropped stashes*». Costa meno, ma il pull successivo resta bloccato e un `git gc` cancella il lavoro
dopo due settimane. Scartato anche rimettere sempre le modifiche nei file: con file scritti a metà si mescolerebbero a quelli di git.

**Che cosa può rompersi**
- `MERGE_AUTOSTASH` senza merge in corso è normale dopo un merge `--squash` riuscito: il commit rimette le modifiche. Il messaggio all'apertura deve dirlo. `SQUASH_MSG` non basta a
  riconoscerlo, perché resta anche dopo aver scartato i file (provato in 7 versioni).
- All'apertura può esserci un pull vivo in un terminale: per questo lì si dice e basta, non si fa da soli.
- Su Windows, finché il file resta aperto, lo stash non si può applicare: va detto (provato W).
- Dopo un *Cancel* anche questi comandi verrebbero annullati: vanno eseguiti fuori dall'annullamento.
- In un repository *reftable* il riferimento non è un file: si legge con git, solo dopo un errore.

**Costo.** Niente nelle azioni riuscite. Dopo un errore 4 processi git (mediana di 5, git da solo): con 10 file 9 ms su Linux e 0,25 s su Windows, con 5 000 file 28 ms e
0,37 s. All'apertura due controlli su file.

## Causa B: il rebase tagliato dentro un commit

**Che cosa fa git.** Segna il commit come fatto (`rebase-merge/done`) prima di applicarlo. Ucciso in mezzo, *Continue* parte dal successivo. Uguale in 2.35,
2.39, 2.42, 2.45 e 2.56, con `pick`, `edit` e `squash`.

**Il meccanismo.** Lo stato si riconosce dai file: un passo segnato come fatto, senza nessuno dei segni di una fermata vera (`stopped-sha`, `message`, `amend`). Funziona anche alla
riapertura, perché non dipende da che cosa ha fermato git. Poi, a *Continue*:

| Git era fermo… | *Continue* |
| :--- | :--- |
| dentro un `pick`, `edit` o `reword` | rimette quel passo in cima alla lista e git lo riapplica |
| lì, ma nel frattempo l'utente ha fatto un commit | va avanti come oggi |
| dentro uno `squash`, un `fixup`, un `merge` o un `reset` | spento, con il motivo; resta *Abort* |
| prima di arrivare alla base (STUDIO-1): il ramo è ancora estratto | spento, come *Skip*; resta *Abort* |

Il secondo caso si riconosce dall'ora: conta solo un commit fatto dopo l'inizio del passo. Il terzo si ferma perché ripetere quei passi non è sicuro: uno `squash` ripetuto raddoppia il
messaggio, e dopo un `merge` saltato (*Pull* con `pull.rebase=merges`) oggi sparisce un ramo intero (provato, anche con git da solo).

**Che cosa vede l'utente**, al posto di *All conflicts resolved*:
- *Git was stopped while it was applying commit 975aca2 'adds four files': it is not in the branch yet. Discard the files it left, if any, then Continue applies it again.*
- *Git was stopped in the middle of a merge of this rebase: it can't go on safely. Abort goes back to where the rebase started.*
- *Git was stopped before it had applied any commit. Abort ends the rebase and gives your uncommitted changes back; new files Git had already written stay, untracked.* Quei file
  restano davvero (provato in 4 versioni): l'esito di *Abort* li nomina.

**Due prototipi.** Il primo perdeva ancora commit, e la contro-revisione l'ha mostrato: per esempio dopo un `amend` a una fermata *Edit*, o con *Cancel* durante un hook. Il secondo è quello della tabella:
undici casi suoi e quattordici della caccia, nessun commit perso; dieci file di test vicini passano.

**Scartato**: rifiutare sempre *Continue*. È il più prudente, ma *Cancel* su un rebase lungo costringerebbe a rifarlo da capo anche per un commit semplice.

**Che cosa può rompersi**
- Git a volte rimette la riga da solo (un file in mezzo): allora non va aggiunta due volte. Coperto dal prototipo.
- L'ora ha la precisione di un secondo: un commit fatto nello stesso secondo dell'inizio del passo fa riapplicare un commit già presente, e git lo trova vuoto. Per un utente è improbabile.
- `fixup -C`, `update-ref` interrotto e una firma fallita non sono provati.

**Costo.** Un `git log -1` a *Continue*, solo in quello stato.

## Causa C: CtrlGit scrive sopra il file

Punti: editor (`code_editor.rs:462`), *Save* di un conflitto (`ops/conflict.rs:811`), `.gitignore` (`ops/gitignore.rs:122`), *Untrack* LFS (`ops/lfs.rs:483`),
*Export Patch* (`ops/patch.rs:601`), *Save This Version As* (`ops/restore.rs:385`), *Export Archive* (git, su richiesta di CtrlGit).

**Perché non «accanto e poi rinominare».** Provato su Windows:

| Il file è aperto da un altro programma che… | Rinominare sopra | Scrivere dentro, come oggi |
| :--- | :--- | :--- |
| permette di leggere e scrivere | **fallisce** | riesce |
| permette solo di leggere, o niente | fallisce | fallisce |
| permette anche di cancellare | riesce | riesce |

Inoltre rinominare perde i permessi dati a mano e i flussi aggiuntivi del file. Sarebbe un passo indietro in un gesto quotidiano.

**Il meccanismo.** Una funzione sola per i file dell'utente:
1. scrive il testo intero in una copia dentro la cartella di git: se il disco è pieno ci si ferma qui, con il file intatto;
2. scrive nel file senza svuotarlo prima, e lo accorcia solo alla fine;
3. se anche così fallisce, rimette i byte di prima; se non può, il messaggio nomina la copia, che ha il testo **nuovo** (quello di prima allora è perso).

La copia è leggibile solo dall'utente: può essere un `.env`. Una copia rimasta dopo un arresto è nominata all'apertura, non cancellata.

Permessi, collegamenti e fine riga restano come oggi. Provato con un prototipo a parte su un disco pieno separato: 60 combinazioni di dimensioni e spazio, nessun file rovinato.

Per le esportazioni la copia sta accanto alla destinazione e poi la sostituisce: lì non ci sono permessi da tenere, e un archivio può essere grande.

**Che cosa vede l'utente**: *Could not save 'dir/b.txt': No space left on device. The file is as it was.* E il *Save* dopo non incolpa più un altro programma.

**Che cosa può rompersi**
- Un disco che scrive altrove anche quando sovrascrive (btrfs, ZFS) può rifiutare anche il passo 3: resta la copia. **Non provato**: il disco piccolo di prova è in memoria.
- L'editor apre il file una volta sola per non seguire un collegamento messo al suo posto: la nuova funzione deve usare quello stesso file aperto.
- Ucciso a metà del passo 2, il file è misto ma la copia c'è. Oggi non c'è niente.

**Costo.** Nessun processo git. Una scrittura in più per salvataggio: circa 0,07 ms su Linux e 0,3 ms su Windows per un file di 10 kB (misurato).

## Causa D: git cancella il file prima di riscriverlo

**Che cosa fa git.** `git apply` toglie tutti i file che la patch tocca, poi li riscrive uno a uno. Se il primo non si può scrivere, gli altri non ci sono più. Un
filtro che fallisce o il disco pieno lasciano il file vuoto o tronco.

**Il meccanismo.** Prima di `git apply` un secondo nome (*hard link*) per ogni file toccato, nella cartella di git. Se git fallisce i file tornano al loro
posto; se riesce, i nomi si tolgono. Non copia niente, quindi funziona anche a disco pieno. Su Windows riesce anche se il file è tenuto aperto (provato W).
I file toccati si leggono dalla patch, senza un altro processo git. Provato con patch semplici, `--index` e `--3way`, su modifica, rinomina, permessi, collegamento ed eliminazione, in 3 versioni:
l'originale resta sempre intatto.

Tre dettagli da non sbagliare:
- una patch fermata a metà lascia anche i file **nuovi** già creati (provato): vanno tolti, solo se prima non c'erano;
- *Apply Patch* e *Apply This File from Stash* provano due volte, la seconda con `--3way`: i file tornano a posto fra le due, e un conflitto della seconda non è un errore da annullare;
- con il worktree su un altro disco, o senza hard link, si copia; se non c'è spazio per la copia si rifiuta prima di toccare qualcosa.

**Che cosa vede l'utente**: *Discard failed: … The file is as it was.* e *Patch not applied: … Every file is as it was.*

**Scartato**: mettere prima i file nel Cestino, come per lo scarto. Riempirebbe il Cestino a ogni *Discard Hunk* riuscito.

**Che cosa può rompersi**: la lettura dei nomi dalla patch deve prenderne semmai uno in più, mai uno in meno (nomi tra virgolette, rinomine, file binari). Se CtrlGit
viene ucciso in quel momento i secondi nomi restano nella cartella di git: vanno riconosciuti all'apertura, come i file messi da parte per un rebase.

**Costo per file**: 0,02 ms su Linux, 0,4 ms su Windows (misurato). Un pezzo o una patch toccano pochi file.

**BIGREPO-8 e LFS-3** hanno la stessa forma, ma l'origine è la rete: la versione da rimettere non è mai arrivata. Il rimedio vero è scaricarla prima di toccare i file,
ed è un altro lavoro (M). Sono bassi e con il Cestino acceso le modifiche sono lì. Propongo di lasciarli in roadmap.

## Causa E: il messaggio ripete solo l'errore

Non è una causa sola. Tre rimedi:

**1. Il core nomina i file già cambiati.** Quando *Restore*, *Discard* o *Hard Reset* falliscono, chi ha lanciato git conosce l'elenco dei file e può confrontarli. Copre RESTOREFILE-9 e RESET-8 b; per
SUBMODULE-7 basta guardare il lock prima di svuotare la cartella, e dire che cosa è già fatto.
- *Restore failed: … 'a.txt' was already replaced; 'ro/b.txt' was not.*

Avevo proposto di riusare il confronto fra elenchi che c'è dopo un *Cancel* (`HalfDone`). **Non basta** (provato): vede solo i nomi nuovi, quindi tace proprio quando un file già modificato è stato
sostituito, e darebbe un falso allarme con un hook che riformatta i file. Resta utile in due punti:
- un checkout **fallito** offre *Put Back* come uno annullato, così il secondo tentativo non fa un secondo stash (FORGEHOOKS-9);
- se il ramo è già cambiato (SCIMMIA2-2, correzione provata nella caccia): *Checkout cancelled, but git had already switched to 'topic'. Your own changes are kept in the stash
  '…': apply it to have them back.*

**2. Un hook `post-checkout` che fallisce non è uno scarto fallito** (FORGEHOOKS-4). Git esegue quell'hook anche per *Discard* e *Restore*, ed esce con il suo codice a lavoro
finito (2.35, 2.45, 2.56). Se l'hook c'è e nessuno dei file risulta ancora modificato: *Discarded 'a.txt', but the post-checkout hook failed.* Un processo git, solo dopo l'errore.

**3. Casi singoli.**
- USCITE-5: la finestra riceve il commit d'arrivo e l'azione da rifare, non il nome del ramo.
- DISCARD-6: dopo un rifiuto del Cestino si guarda quali file ci sono ancora, e si dice dove sono le copie degli altri.
- OPERATION-11: all'apertura, se il primo stash è un autostash di CtrlGit, una riga lo nomina. Applicarlo resta un gesto dell'utente.

**Che cosa può rompersi**: dire «git ha cambiato» di un file salvato dall'utente nello stesso momento. La frase deve descrivere i file, non dare la colpa.

**Costo.** Un processo git, solo dopo un errore.

## Causa F: il recupero

**STASHAPPLY-1.** `git fsck` esce con un errore se un riferimento è rotto, ma ha già scritto ciò che ha trovato. CtrlGit lo butta. Provati dieci danni in 4 versioni di git: in otto lo
stash perso è nell'uscita (ramo predefinito rinominato, file di un ramo vuoto dopo un'interruzione di corrente, *reflog* con un commit mancante, worktree rotto…). In uno, un oggetto
illeggibile, git si ferma davvero; nell'altro lo stash non si riusciva nemmeno a fare.

*Correzione*: tenere ciò che è arrivato e dire che può mancare qualcosa.
- *Found 1 lost commit. Git reported damaged references, so some may be missing (refs/remotes/origin/HEAD: see the Git Console).*
- Senza risultati, mai *No lost commits*: *None found, but the search could not finish: …*

**LFS-1.** Finché un worktree ha un autostash fermo, la pulizia automatica non parte e quella a mano rifiuta: *Nothing was pruned: a stopped merge or rebase has uncommitted changes set aside, and their
LFS files may be only here.* Dice *Continue or Abort it first* solo se un'operazione c'è davvero: dopo un pull fallito non c'è, e dal passo 2 il messaggio indica il pulsante. Pochi controlli su file, nessun processo. Chiedere conferma al server (`--verify-remote`) sembrava la strada giusta, ma da sola non
basta e porta la pulizia in rete: resta alla fase 5, con LFS-4.

## Un guardiano che legge i sorgenti: dove sì e dove no

| Dove | Il test fallisce se… | Vale? |
| :--- | :--- | :--- |
| Causa A | una funzione lancia `merge`, `pull` o `rebase` e non passa dalla funzione che guarda l'autostash prima e dopo | sì, come `history_moves.rs` |
| Causa C | `fs::write`, `File::create` o `set_len` compaiono fuori dalla funzione unica, salvo eccezioni contate (file di CtrlGit e di git) | sì |
| Causa D | `git apply` senza `--cached` o `--check` compare fuori dalla funzione che tiene i file | sì, nello stesso test |
| Cause B, E, F | — | no: è una frase o uno stato, serve il test di ogni caso |

## I passi

Ogni passo ha i suoi test visti fallire prima, scheda, guida e `CHANGELOG.md` nello stesso commit. Suite completa su Linux e Windows una volta sola, alla fine.

| Passo | Chiude | Taglia | Primi test |
| :--- | :--- | :---: | :--- |
| **1. Il recupero** | STASHAPPLY-1, LFS-1 | S | `reflog_lost_commits__works_when_the_remote_head_dangles`, `lfs_prune__waits_for_a_stopped_pull` |
| **2. L'autostash** | MERGEPULL-1, MERGEPULL-2, FORGEHOOKS-2, CANCEL-1 | M | `sync_pull__stopped_midway_puts_the_changes_back`, `sync_pull__stopped_midway_with_a_file_in_use_puts_them_in_the_stash_list`, `sync_pull__is_refused_over_changes_still_set_aside`, `operation_abort__refused_keeps_the_autostash`, `merge_into_current__a_squash_keeps_its_autostash` |
| **3. Il rebase a metà** | REBASE-2, CANCEL-2, STUDIO-1 | M | `operation_continue__applies_the_commit_git_was_stopped_in`, `operation_continue__after_an_amend_at_an_edit_stop_keeps_the_next_commit`, `operation_continue__is_off_inside_a_merge_step`, `operation_continue__is_off_before_the_first_commit` |
| **4. Le scritture di CtrlGit** | EDITOR-3, CONFLICT-7, STUDIO-2; EDITOR-5, EDITOR-6 | M | `editor_save__on_a_full_disk_keeps_the_file`, `editor_save__keeps_mode_links_and_acl`, `export_archive__refused_keeps_the_one_there` |
| **5. I file tenuti mentre git scrive** | STAGELINES-7, PICKAPPLY-3, RESTOREFILE-7 | M | `changes_discard_hunk__a_failed_filter_keeps_the_file`, `patch_apply__stopped_midway_puts_every_file_back_and_takes_the_new_ones_away` |
| **6. I messaggi** | SCIMMIA2-2, FORGEHOOKS-4, USCITE-5, DISCARD-6; RESET-8 b, RESTOREFILE-9, SUBMODULE-7, FORGEHOOKS-9, OPERATION-11 | M–L | `branch_checkout__cancelled_after_the_switch_names_the_stash`, `changes_discard__a_failed_post_checkout_is_still_a_discard` |
| **7. I piccoli** | vedi sotto | S–M | uno per difetto |

**Perché quest'ordine.** Il 1 protegge il recupero su cui conta tutto il resto, ed è il più breve. Il 2 è il caso più probabile, su Windows. Il 6 viene dopo il 2 e il 5 perché le sue frasi dicono dove
essi hanno messo il lavoro.

**Passo 7**, uno indipendente dall'altro:
- RESET-8 a: il controllo di git prima del Cestino, che oggi si fa solo in certi casi;
- BIGREPO-5: se *Apply* dello sparse checkout fallisce, si rimette la configurazione di prima;
- STASHAPPLY-W1: i file aperti si guardano anche a Cestino spento;
- WINDOWS-5: dopo un *Cancel* del pull si toglie un lock solo se è nato dopo la fine del fetch;
- dalla roadmap: V5C-4 (gli hook scritti nella configurazione hanno anche loro i dieci secondi) e il minore 24 (`CHERRY_PICK_HEAD.lock`). Letti, non provati.

**Fuori dalla 0.36, in roadmap con il loro «fatto quando»**
- BIGREPO-8 e LFS-3: scaricare prima (M). Bassi, e il Cestino li copre.
- Il minore 12, *Cancel* che aspetta l'hook senza dirlo: niente si perde.
- *Cancel* su macOS che manca un processo appena nato: nessun Mac per provarlo.

## Le domande per Matteo

✅ Il 25/12/2026 Matteo ha detto sì ai quattro consigli.

1. **Dopo un pull fallito, le modifiche tornano nei file da sole?** Consiglio: **sì, quando i file sono puliti**; altrimenti vanno nella lista degli stash e il messaggio lo dice.
   L'alternativa è metterle sempre nella lista: più prevedibile, ma ogni volta devi applicarle tu.
2. **Se aprendo un repository c'è un lavoro messo da parte da un pull interrotto, CtrlGit lo rimette da solo?** Consiglio: **no, lo dice e offre un pulsante**. In un terminale
   potrebbe esserci un pull ancora in corso. È un pulsante nuovo, ma senza quello serve un comando a mano.
3. **Se un rebase è stato fermato in un punto dove riprendere non è sicuro, CtrlGit spegne *Continue* e lascia solo *Abort*?** Consiglio: **sì**. Succede con *Cancel* dentro uno
   `squash` o un merge. Con *Abort* si ricomincia da capo; oggi *Continue* dice «completato» e può perdere un ramo intero. Per un commit semplice *Continue* lo riapplica e basta.
4. **Quanto entra nella 0.36?** Consiglio: **i passi 1–6 di sicuro, il 7 se c'è tempo**, e BIGREPO-8 con LFS-3 in roadmap. I passi 1–5 rimettono il lavoro al suo posto; il 6 corregge soprattutto frasi false.

## Che cosa non è verificato

- **btrfs e ZFS a disco pieno**, per la causa C: la prova è su un disco in memoria.
- **macOS**: niente.
- **La finestra su Windows**: là ho provato git, le scritture e due difetti nel core, non i clic. Con un file aperto git può chiedere *File in Use* prima di arrendersi.
- **I prototipi** coprono il pull e *Continue* di un rebase; merge, fast-forward, *Abort* rifiutato e apertura sono provati solo con git da solo.
- Le voci segnate *letto* nella tabella, la causa D con file binari e con la lettura dei nomi dalla patch.
- **Un file salvato dall'utente mentre `git apply` lavora**: non provato.
- **Il passo 7**: la contro-revisione non l'ha guardato.

## Com'è andata

Tutti e sette i passi, un commit ciascuno. Che cosa è diverso da come era scritto qui:
- **BIGREPO-5**: invece di rimettere la configurazione, CtrlGit guarda prima se un altro git tiene l'indice, e non comincia;
- **i file tenuti (causa D)**: un secondo nome cambia l'ora di modifica dell'inode, e `git apply --index` e `--3way` rifiutavano ogni
  file fermo da più di un secondo. L'ha trovato la suite, prima dell'unione: per quei comandi git ora non guarda quell'ora;
- **RESET-8 a** costa un processo di git in più, solo quando un *Hard Reset* ha qualcosa da mettere nel Cestino;
- **FORGEHOOKS-9**: un checkout fallito chiede solo se i file di git ci sono davvero, letti su un thread;
- **RESTOREFILE-9 e RESET-8 b**: i file già cambiati li legge il core con un `git diff`, solo dopo un errore.

Due contro-revisori indipendenti, in due giri, hanno trovato difetti che i test non vedevano, quasi tutti nelle correzioni stesse:
- *Continue* rimetteva nel ramo un commit che l'utente aveva tolto dalla lista, raddoppiava un commit già fatto nello stesso secondo, e
  si spegneva a una fermata normale; un ramo impilato poteva sparire;
- un *Hard Reset* mai cominciato attribuiva a git le modifiche dell'utente, e consigliava di scartarle;
- con un hook `post-checkout` presente, un ripristino fallito era detto fatto;
- la correzione di uno di questi toglieva uno stash che teneva l'unica copia di una modifica: trovato al secondo giro.

Poi la regia ha fermato merge, rebase e checkout in un istante a caso, migliaia di volte: restava la **fine** di un merge e di un
rebase, quando git ha già finito e sta rimettendo le modifiche. *Continue* faceva un secondo commit di merge, a volte con dentro il
lavoro non committato, o falliva per sempre. Ora CtrlGit lo riconosce e chiude (`ops/ended.rs`).

Tutti corretti, quasi tutti con un test. Il rebase è provato uccidendo git prima di ogni sua scrittura, in dieci rebase diversi e con
quattro versioni di git (2.39, 2.42, 2.45, 2.56).

**Resta, in [roadmap](../ROADMAP.md)**: un punto di pochi microsecondi subito dopo un `exec`, due casi rari, BIGREPO-8 e LFS-3.

## Che cosa ha cambiato la contro-revisione

Tredici rilievi, quasi tutti provati; nessuno smentisce le cause. I più importanti, già dentro il testo:
- **causa B**: il primo prototipo perdeva ancora commit in tre casi e raddoppiava il messaggio di uno `squash`. Il meccanismo è rifatto, e la taglia sale da S–M a M;
- **causa A**: con git 2.35–2.43 un secondo pull sovrascrive l'autostash. Ora si guarda anche prima, non solo dopo;
- **causa E**: il confronto fra elenchi non vede i casi che contano. I file li nomina il core, e la taglia sale;
- **frasi false**: «Abort puts everything back» e «Continue or Abort it first» non erano vere in ogni stato;
- **domanda 3**: mancava.

Non è riuscita a smentire: `git merge --quit`, gli hard link sotto `git apply`, LFS-1 anche da un worktree collegato, la tabella di Windows, il conto dei difetti.

Prove, script e prototipi sono sul nodo Linux in `~/.cache/ctrlgit-review/fase2-036/`: `bin/cg` è il recinto in cui girano, `prove/` gli script, `esiti/` le uscite,
`revisione/` le prove della contro-revisione.
