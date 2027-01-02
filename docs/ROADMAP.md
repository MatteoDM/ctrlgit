# Roadmap: cosa resta da fare

L'unico posto per le voci aperte di CtrlGit. Quello che è fatto sta nel `CHANGELOG.md`; le
revisioni e i piani chiusi, con il dettaglio di ogni correzione, sono in
[`docs/reviews/`](reviews/README.md).

Come si tiene: una voce fatta si toglie da qui e va nel `CHANGELOG.md`; una voce nuova entra nella
sezione giusta, in ordine di utilità. Aggiornata al 2026-12-05 con la pulizia della roadmap: ogni
voce controllata contro il codice e git, con una contro-revisione; le voci tolte (con la prova),
unite e spostate, e la lista unica per la sessione Windows, sono in
[`reviews/PULIZIA_ROADMAP_2026-12-05.md`](reviews/PULIZIA_ROADMAP_2026-12-05.md).
Gli aggiornamenti di prima sono nella storia di git di questo file.

Revisione della release del 06/12/2026: [`reviews/REVISIONE_RELEASE_2026-12-06.md`](reviews/REVISIONE_RELEASE_2026-12-06.md)
(diff `v0.28.0..3d9f537e`). B1, B2, I1, I3 e i minori 6, 9 e 23 corretti prima della release;
I2 e il minore 10 corretti il 06/12/2026 dopo la v0.29.1; 14 dei 27 minori (1–5, 7, 8, 12–15, 22, 24, 25, uniti per tema; il 7 con ciò che resta del 6) sono nelle voci qui sotto che la citano; gli altri
minori (11, 16–21, 26, 27) restano solo nel documento.

Revisione della release del 07/12/2026: [`reviews/REVISIONE_RELEASE_2026-12-07.md`](reviews/REVISIONE_RELEASE_2026-12-07.md)
(diff `v0.29.1..main`). I1, il testo di I2 (il titolo della voce del CHANGELOG e i *Known issues*) e i minori
1, 2, 5, 7, 9, 12, 15, 16, 18, 22 e 25 corretti prima della release (*Correzioni del 07/12/2026* in fondo al
documento); il codice di I2 e I3 corretto il 07/12/2026 dopo la v0.30.0 (ciò che resta di I2 ha una voce qui
sotto); tutti gli altri minori (3, 4, 6, 8, 10, 11, 13, 14, 17, 19–21, 23, 24, 26–36) sono nelle voci qui sotto
che la citano.

Revisione della release del 10/12/2026: [`reviews/REVISIONE_RELEASE_0.31.0.md`](reviews/REVISIONE_RELEASE_0.31.0.md) (diff `v0.30.1..0ab572c6`, la 0.31). I1, I2 e i minori 1, 2,
3, 6, 11 e 20 corretti prima della release (fase 5b di [`reviews/PIANO_0_31.md`](reviews/PIANO_0_31.md)); gli
altri 21 minori (4, 5, 7–10, 12–19, 21–27) sono nelle voci qui sotto che la citano, il 4 anche nei *Limiti noti*.

Revisione mirata della 0.32, 13/12/2026: [`reviews/REVISIONE_MIRATA_0.32.md`](reviews/REVISIONE_MIRATA_0.32.md) (diff `v0.31.0..a254e7ae`). I1–I9 e i minori 1, 7, 25 e 26 corretti prima della release (fase 8b di [`reviews/PIANO_0_32.md`](reviews/PIANO_0_32.md)); gli altri 25 minori (2–6, 8–24, 27–29) e le domande D3–D7 sono chiusi nella 0.33 ([`reviews/PIANO_0_33.md`](reviews/PIANO_0_33.md)): i minori 2–6 e le domande D3 e D6 nella fase 3, i minori 8–10 e 18–23, il residuo di I1 e le domande D4, D5 e D7 nella fase 4 (il residuo di I1 e il minore 20 erano nei *Known issues* della 0.32.0), i minori 11–17, 24, 27 e 28 nella fase 5, il 29 come limite (*Limiti noti*). Le misure della fase 5 sono in [`reviews/MISURA_FASE5_0.33.md`](reviews/MISURA_FASE5_0.33.md): la lettura dello stato più lenta nella 0.31.0 che nella 0.30.1 era disposizione del codice (allineati, 2–6 ms, non 25), e la voce è chiusa.

Revisione mirata della 0.33, 16/12/2026: [`reviews/REVISIONE_MIRATA_0.33.md`](reviews/REVISIONE_MIRATA_0.33.md) (diff `v0.32.0..71254e73`, fase 10 di [`reviews/PIANO_0_33.md`](reviews/PIANO_0_33.md)). Nessun bloccante, 4 importanti (I1–I4) e 28 minori, più 5 punti che c'erano già nella 0.32.0. La fase 10b (16/12/2026) ha corretto i 4 importanti, 13 minori e il menu dello stash nel grafo, la 10c altri 4 minori (2, 15, 17, 19) e il test del deinit instabile su Windows; la fase 1 del piano 0.34 il 18 e la fase 8 tutto il resto, tranne il 21 (voce dei nomi B1/B2): voce *Correzioni della revisione mirata della 0.33* (*Media priorità*).

Revisione mirata della 0.34, 20/12/2026: [`reviews/REVISIONE_MIRATA_0.34.md`](reviews/REVISIONE_MIRATA_0.34.md) (diff
`v0.33.0..417e4fb1`, fase 9 di [`reviews/PIANO_0_34.md`](reviews/PIANO_0_34.md)). 2 bloccanti (B1, B2, già nella 0.33), 12
importanti (I1–I12) e 38 minori: voce *Correzioni della revisione mirata della 0.34* (*Media priorità*).

Revisione mirata della 0.36, 28/12/2026: [`reviews/REVISIONE_MIRATA_0.36.md`](reviews/REVISIONE_MIRATA_0.36.md) (diff
`v0.35.0..77d21201`). Gli importanti e una parte dei minori corretti prima della release (*Esito delle
correzioni* nel documento); gli altri sono nella voce *I resti della rilettura mirata della 0.36* (*Alta priorità*).

Revisione mirata della 0.37, 01/01/2027: [`reviews/REVISIONE_MIRATA_0.37.md`](reviews/REVISIONE_MIRATA_0.37.md) (diff `v0.36.0..f371077e`): corretti i difetti nuovi e cinque che c'erano già;
ciò che resta è nella voce *I resti della rilettura mirata della 0.37* (*Alta priorità*).

Piani chiusi il 30/11/2026: [`reviews/PIANO_DOPO_REVIEW_2026-11-25.md`](reviews/PIANO_DOPO_REVIEW_2026-11-25.md)
(fasi 1–10, la release v0.25.0) e [`reviews/PIANO_ROADMAP_PARALLELO.md`](reviews/PIANO_ROADMAP_PARALLELO.md)
(filoni A–D, in `main` dal 15/11).

Review chiusa il 02/12/2026: [`reviews/CODE_REVIEW_2026-12-01b.md`](reviews/CODE_REVIEW_2026-12-01b.md)
(da `185446d`), fasi 1–7 del suo piano fatte, i suoi test esplorativi in
[`reviews/CODE_REVIEW_2026-12-01b_tests/`](reviews/CODE_REVIEW_2026-12-01b_tests/README.md). Ciò che resta: *Punti
aperti della review 2026-12-01b* in *Bassa priorità* e la voce Windows e macOS della sezione 2.

Review e piano chiusi il 01/12/2026: [`reviews/CODE_REVIEW_2026-12-01.md`](reviews/CODE_REVIEW_2026-12-01.md),
fasi 1–5 e 4b del suo piano fatte (la 4b: due difetti nati dall'unione delle fasi parallele), i suoi test
esplorativi in [`reviews/CODE_REVIEW_2026-12-01_tests/`](reviews/CODE_REVIEW_2026-12-01_tests/README.md); con lei
si chiude [`reviews/PIANO_RISTRUTTURAZIONE_PASSI_2_4.md`](reviews/PIANO_RISTRUTTURAZIONE_PASSI_2_4.md) (passi 2
e 4 della ristrutturazione). Ciò che resta di tutti e due: *Residui della ristrutturazione* e *Punti aperti
della review 2026-12-01* in *Bassa priorità* e la voce Windows e macOS della sezione 2.

Piano chiuso il 07/12/2026:
[`reviews/PIANO_RISTRUTTURAZIONE_RESIDUI.md`](reviews/PIANO_RISTRUTTURAZIONE_RESIDUI.md) (fasi 1a–6,
dal 04/12/2026), con cui si chiude la voce di *Alta priorità* "Ristrutturazione: le protezioni in un punto
solo" (passi 1–4, review 2026-11-26, sezione 12): ciò che resta è in *Residui della ristrutturazione*
(*Bassa priorità*), nelle voci del generatore e dell'autostash che la citano e nella voce Windows del
piano (sezione 2).

Review chiusa il 27/11/2026: [`reviews/CODE_REVIEW_2026-11-26.md`](reviews/CODE_REVIEW_2026-11-26.md),
fasi 1–8 e 5b del piano fatte (con i passi 1 e 3 della ristrutturazione); i suoi test esplorativi sono in
[`reviews/CODE_REVIEW_2026-11-26_tests/`](reviews/CODE_REVIEW_2026-11-26_tests/README.md).

Review chiusa il 26/11/2026: [`reviews/CODE_REVIEW_2026-11-25.md`](reviews/CODE_REVIEW_2026-11-25.md),
fasi 1–10 del piano fatte, la fase 11 (Windows) è la voce della sezione 2 qui sotto. Le voci che la
citano danno il punto (C1, M25, D14…) o la fase; i test che falliscono ancora per una voce aperta
sono in [`reviews/CODE_REVIEW_2026-11-25_tests/`](reviews/CODE_REVIEW_2026-11-25_tests/README.md).

Piano chiuso il 21/11/2026: sedici voci piccole delle sezioni 1 e 4 (più i testi con spazi in mezzo) in
[`reviews/PIANO_CORREZIONI_PICCOLE_2026-11-18.md`](reviews/PIANO_CORREZIONI_PICCOLE_2026-11-18.md). Resta qui
il test instabile `inproc_setting` (punto 14, causa non trovata); il test del punto 13 non riprodotto è
chiuso con la pulizia del 05/12/2026.

Piani chiusi il 17/11/2026:
[`reviews/PIANO_BITBUCKET_PR_REPO_ENORMI.md`](reviews/PIANO_BITBUCKET_PR_REPO_ENORMI.md)
(Bitbucket nelle PR e nella CI, creare la PR nell'app, status in process sui repository enormi: nel
`CHANGELOG.md`) e [`reviews/PIANO_UI_2026-11-17.md`](reviews/PIANO_UI_2026-11-17.md) (22 punti di
interfaccia segnalati da Matteo, in sette fasi). Quello che hanno lasciato aperto è nelle voci che li
citano.

## 1. Funzionalità

**Come è stato fatto l'elenco** (2026-11-14, su v0.21.0): l'inventario di ciò che CtrlGit ha
(i circa 100 comandi della palette, le circa 210 funzioni pubbliche di `ctrlgit-core::ops`, le voci dei menu
di commit, file, branch e sidebar, le impostazioni di `AppConfig`) è stato confrontato con circa
110 funzioni di Client A, Client B, Client C, Client D, Client E, Client F, Client K con
Client H e Client I. Ogni voce qui sotto è stata cercata nel codice e nel `CHANGELOG.md` e non c'è.
Tra parentesi, i client che ce l'hanno.

### L'ordine del lavoro

Deciso il 31/12/2026: Matteo vuole **chiudere tutte le voci aperte, una dopo l'altra**, senza più un traguardo chiamato «1.0»; l'ordine
l'ha lasciato alla regia. Più persone usano CtrlGit ogni giorno per lavoro dalla 0.34: per questo ciò che può perdere lavoro viene prima della
velocità, e un aggiornamento dalla 0.34 deve tenere le impostazioni. Ogni fase è su `main` prima che cominci la seguente. Dove questo documento o
un piano dice ancora «prima della 1.0» o «dopo la 1.0», vale il posto che la voce ha qui.

1. ✅ **La 0.37**: **uscita il 01/01/2027** ([rilettura mirata](reviews/REVISIONE_MIRATA_0.37.md)); i pacchetti sono scaricati e le somme
   controllate. Non provati: l'installer di Windows sopra una 0.34 e i token nel portachiavi dopo l'aggiornamento. Il passo 6 della storia
   lunga non si fa (il motivo è nella sua voce).
2. **Ciò che si può ancora perdere**: le fasi 6–10 del [piano per radici](reviews/PIANO_PER_RADICI.md); ✅ la 6 è fatta il
   01/01/2027 ([studio](reviews/STUDIO_FASE6_0.38.md)), la 7 il 02/01/2027 ([studio](reviews/STUDIO_FASE7_0.38.md)), la prossima è la 8. In parallelo, in un ramo che si
   butta: la prova che un solo elenco leggero regga tutte le viste del grafo, e una prova automatica contro l'azione sul commit sbagliato.
3. **Il grafo rifatto con il modello a indice** (*Media priorità*), una versione sua, se la prova del punto 2 dice che regge.
4. **La finestra dice il vero**: le fasi 12–16 del piano per radici.
5. *Il confine di sicurezza*, *I casi trovati leggendo i difetti di altri client*, e i difetti della caccia rimasti fuori dal piano.
6. Le milestone M4 e M5: la palette.
7. Il confronto di tutte le schede con il codice.
8. Il resto di questo documento: *Media*, poi *Bassa priorità*. Le poche funzioni nuove si chiedono a Matteo una per una.
9. Le verifiche dal vivo: Windows 10 e 11, gli account veri.
10. La documentazione e la revisione completa.
11. In fondo, quattro settimane d'uso senza funzioni nuove.

### Alta priorità

- [ ] **La 0.35: dipendenze, I6 e I7, release da GitHub Actions** (decisa da Matteo il 21/12/2026; le prove sono in
  [`reviews/VALUTAZIONE_DIPENDENZE_2026-12.md`](reviews/VALUTAZIONE_DIPENDENZE_2026-12.md), i rami `eval/*` e
  `~/.cache/ctrlgit-eval` restano finché la 0.35 non li ha usati). Dopo, la 0.36 (voce sotto), poi il periodo d'uso verso la
  1.0. In quest'ordine, ognuno nel suo commit:
  1. ✅ `gix` 0.91 (PR #11, ramo `eval/gix091`), fatto il 22/12/2026. Il rinvio a git della 0.34.1 per i file con
     `working-tree-encoding` è tolto: `UTF-16` con BOM e `ISO-8859-1` si leggono in process ovunque, uguali a git
     (anche su Windows). Le feature `encoding-western`, `encoding-legacy` e `encoding-asian` sono attive **solo su
     Linux** (`crates/ctrlgit-core/Cargo.toml`): le tabelle di gitoxide sono quelle di glibc, che git usa lì; Git per
     Windows usa GNU libiconv, che rifiuta lo 0x80 di GBK dove glibc legge €, e l'iconv di macOS non è verificabile qui.
     Decisione di Matteo del 22/12: su Windows e macOS quei file vanno a git, come nella 0.34.1. Restano a git
     ovunque, con un test ciascuno, `UTF-16` senza BOM (git non lo converte: *BOM is required*) e un nome di codifica
     che gitoxide non conosce. **Cartella illeggibile**: `git status` la salta con un avviso e elenca il resto; gix-dir
     0.33 fa lo stesso, con risultato identico. Matteo ha deciso il 22/12 di restare in process (prima si passava a
     git); il log dice quante cartelle sono state saltate. Il test `…an_unreadable_folder_is_named_by_the_walk` è
     diventato `…is_passed_over_as_git_passes_it`, con il confronto con git in `inproc_vs_cli.rs`; una cartella di file
     tracciati che non si apre manda ancora lo stato a git. Due status corretti (submodule sostituito da un file,
     eseguibile sostituito da un link simbolico), con test che falliscono sulla 0.34.1. **Misure** (`bench_status`,
     mediane):

     | | Linux, funzioni allineate, 9 giri alternati | Windows, 6 giri alternati |
     | :--- | :--- | :--- |
     | `files100k` | 53,1 → 53,2 ms | 135,1 → 137,0 ms (+1,4 %, intervalli sovrapposti) |
     | `big-sparse` | 25,9 → 26,6 ms (+2,7 %) | 50,7 → 52,2 ms (+3,0 %, in tutti i giri) |
     | `big-history` | 20,6 → 20,6 ms (3 giri) | 45,7 → 46,9 ms (+2,7 %, in tutti i giri) |

     Stessi processi git prima e dopo. Matteo ha accettato il +1–3 % anche su Windows (22/12). Le misure di Windows
     sono state prese con le tabelle attive, prima che diventassero solo Linux: lo status di quei repository non legge
     file con `working-tree-encoding`, quindi non cambiano. Binario release Linux: 102,33 → 103,60 MB (79,13 → 80,28 MB
     senza simboli), di cui 0,84 MB le tabelle; senza tabelle, come su Windows e macOS, 102,76 MB (79,44). **Non
     misurato**: macOS, dove la 0.91 limita lo status a tre thread; da misurare sul runner macOS di GitHub con la
     release da Actions (punto 6). Lì la CI esegue anche i test delle codifiche per la prima volta.
  2. ✅ `notify` 9.0.1 (PR #12), fatto il 22/12/2026. Lo usa solo `watcher.rs`. Due cambi nel codice: una notifica persa
     (coda del sistema piena) ora conta come un cambiamento, mentre prima si aspettava il timer; e al sistema non si
     chiedono più aperture e chiusure, né su Windows le creazioni, per cui la 9 aprirebbe ogni file creato (`*.lock`
     compresi) sotto gli occhi dell'antivirus. Cinque test nuovi in `watcher.rs`: cartelle di `refs/` create, tolte,
     rifatte e rinominate, worktree collegato, merge in sospeso, cartella git che sparisce, notifiche perse.
     **Misure** (`bench_watcher`, nuovo; 5 000 ref sciolti in 500 cartelle, 3 giri alternati, mediane dei tre):

     | | Linux | Windows, Defender spento |
     | :--- | :--- | :--- |
     | avvio dell'osservazione | 12,5 → 6,7 ms | 0,67 → 0,59 ms |
     | git scrive e cancella 1 000 ref, osservato | 82,9 → 80,8 ms | 3,0 → 3,0 s |
     | aggiornamenti per raffica (2 000 ref nuovi; tolti; 20 commit con ramo; `pack-refs`) | 1 → 1 ciascuna | 2 → 2 ciascuna |
     | processi git di CtrlGit per raffica | 0 → 0 | 0 → 0 |

     **Non misurato**: Windows con un antivirus acceso; macOS, dove la suite gira sulla CI dopo il push. **Resta come
     prima**: dopo una notifica persa su Linux, una cartella di `refs/` nata in quel momento non è osservata, e ciò
     che vi si muove si vede al timer (5 s, 30 con la finestra dietro). **Trovato, c'era già**: il messaggio del
     watcher non sveglia la finestra, quindi con la finestra ferma un commit fatto da terminale si vede al timer e non
     entro 2 secondi (riga **Differs** di `repo.auto-refresh`; in `docs/spec/roadmap.md`, *Not planned*, senza
     milestone: da decidere). Il test del submodule fallito nella valutazione è un difetto di *Cancel* che c'era già:
     punto 2b.
  2b. ✅ *Cancel* su Linux e macOS poteva lasciare l'`index.lock` di un git nipote, fatto il 22/12/2026.
     **Causa**: `exec::stop_process_tree` mandava `SIGTERM` al gruppo, aspettava solo il capofila e appena usciva
     mandava `SIGKILL` a tutti. In `git submodule update` il lock lo tiene il `git checkout` avviato dal capofila, che
     poteva non averlo ancora tolto. C'era già prima di `notify` 9. **Correzione**: `SIGKILL` arriva solo se dopo 2 s
     nel gruppo c'è ancora qualcuno (`exec::stop_group`); a un gruppo visto vuoto non si mandano più segnali. L'offerta
     *Remove Git Lock File* trova anche il lock di un submodule, quello che l'errore nomina, senza cercare in tutti i
     submodule, e arriva anche dopo il rifiuto di uno scarto, il cui messaggio la prometteva già. Resta la regola di
     prima: su Unix CtrlGit non toglie da solo un lock. All'uscita, un clone annullato ha 3 s invece di 2.
     **Misure** (Linux, dal primo segnale all'ultimo, mediane di 12 giri):

     | | prima | dopo |
     | :--- | :--- | :--- |
     | *Cancel* di un checkout | 20,1 ms | 1,2 ms |
     | *Cancel* di un `git submodule update` | 20,1 ms | 1,1 ms |
     | un nipote che ignora `SIGTERM` (hook, helper) | 23 ms | 2,01 s, su un thread suo |
     | il test del submodule con la rimozione del lock rallentata di 60 ms | 0 su 8 | 8 su 8 |
     | lo stesso test a macchina carica, senza ritardi | 457 su 458 (453 su 458 nella sessione che l'ha trovato) | 458 su 458 |

     **Non misurato**: macOS, dove il codice è lo stesso e la suite gira sulla CI dopo il push. **Limite noto**: in un
     contenitore il cui primo processo non raccoglie i processi finiti, un *Cancel* può durare tutti i 2 s. Con le letture
     in processo spente (`ctrlgit.git.inProcessReads`), il lock di un submodule che ha una cartella `.git` sua si offre solo
     aprendo il submodule: leggere `.gitmodules` con git fermerebbe la finestra.
  3. ✅ Il resto del gruppo *compatible* (PR #20, che ha sostituito la #18), fatto il 23/12/2026: `chrono` 0.4.46,
     `env_logger` 0.11.13, `two-face` 0.5.3 (bat 0.27), `which` 8.0.7, `getrandom` 0.4.4, `sha2` 0.11.3, `trash` 5.4.2 e
     `ssh-key` **0.7.1** invece della 0.7.0 della PR: è l'ultima, e la sua correzione di sicurezza (i permessi di
     `write_openssh_file`) riguarda una funzione che CtrlGit non usa. Nel lock cambiano solo questi crate e ciò che
     richiedono.
     **`trash` 5.4.2, sì** (Matteo, 23/12). Sposta i file uno alla volta, ma è più veloce. `bench_discard_all` con il
     Cestino vero di Windows, `files100k`, Defender spento, giri alternati (5, 5, 5 e 3), mediane; tempo di CtrlGit e del
     Cestino, senza i comandi git:

     | file cambiati + nuovi | 5.4.0 | 5.4.2 |
     | :--- | :--- | :--- |
     | 10 + 5 | 0,29 s | 0,22 s |
     | 100 + 20 | 1,05 s | 0,77 s |
     | 1 000 + 200 | 8,0 s | 6,2 s |
     | 5 000 + 1 000 | 33,1 s | 28,1 s |

     Corregge due blocchi della 5.4.0, riprodotti: su Windows lo scarto di una cartella nuova con percorsi oltre 260
     caratteri non aveva risposto dopo 20 s; su Linux, con il Cestino su un altro filesystem, un collegamento a una
     cartella riempiva il Cestino senza fine (6,4 milioni di file vuoti in 7 minuti). Che cosa fa CtrlGit negli altri casi:

     | caso | con la 5.4.0 | con la 5.4.2 |
     | :--- | :--- | :--- |
     | Windows, un file `aux.txt` | nel Cestino | rifiutato prima di spostare qualcosa, con il nome |
     | Windows, nome che finisce con punto o spazio | git non lo tocca: gli altri vanno nel Cestino, poi `git clean` fallisce e CtrlGit lo dice | uguale |
     | Windows, disco di rete o un file più grande del Cestino | CtrlGit rifiuta prima (per la misura, se Windows ne ha una impostata) | uguale; il crate ora rifiuta anche da sé: prima, sul disco di rete cancellava per sempre, e per un file troppo grande lo chiedeva Windows |
     | Linux, collegamento simbolico, Cestino su un altro filesystem | nel Cestino una copia del file puntato | lo scarto è rifiutato prima di spostare qualcosa: CtrlGit passa i collegamenti per primi (`links_first`) |

     In nessuno di questi casi un file è cancellato per sempre senza dirlo. Resta com'era: molti file che insieme superano
     il Cestino di Windows li ferma solo il controllo di CtrlGit, che legge la misura dal registro; dove manca (misura
     predefinita, o un disco montato in una cartella) Windows può fare posto togliendo i più vecchi.
     **`two-face`**: corregge un blocco che c'era nella 0.34.1. Una riga JavaScript come `a /* nota */` (anche in HTML e
     Svelte; un file di npm fra i 1 350 file provati) non finiva mai: un core al 100 % e nessun colore in nessun file fino al
     riavvio, visto nella finestra vera. I colori cambiano solo in Rust (`async`, `await`), Kotlin e CSV fra virgolette;
     nuovi Caddyfile, CUE, COBOL; tutte le altre lingue provate, circa 140, sono identiche;
     `every_grammar_runs_with_the_pure_rust_regex_engine` passa. Caricamento delle grammatiche 1,74 → 1,81 ms.
     **`ssh-key`**: 32 giri di bcrypt invece di 16 per le chiavi nuove. Crearne una o aprirla: 113 → 227 ms su Linux,
     126 → 252 ms su Windows, sempre fuori dal thread della finestra. Le chiavi fatte prima si aprono ancora (test con una
     chiave della 0.34.1) e quelle nuove le legge `ssh-keygen`. Binario release Linux: 103,83 → 103,91 MB (80,43 → 80,51
     senza simboli).
     **Non misurato**: il Cestino di Windows con un antivirus acceso; macOS, dove la suite gira sulla CI dopo il push.
  4. ✅ `merman` 0.13.1 (al posto della PR #10), fatto il 23/12/2026, con le feature `parity-svg`, `layout-dagre` e, in
     più rispetto alla valutazione, `rough-svg`; i sorgenti si leggono come Mermaid 12
     (`CompatibilityPolicy::Mermaid12`). Con le sole due feature e la lettura di Mermaid 13, che è la predefinita,
     diagrammi validi che oggi si disegnano erano rifiutati (`look: handDrawn`, `layout: elk`, `flowchart-elk`, le
     ancore YAML nel front matter) e i bordi delle classi si schiarivano. Il motore ELK (EPL-2.0) resta fuori: chi lo
     chiede ha Dagre, come prima. **Confronto** con la 0.10 su 4 431 diagrammi dei dieci tipi (2 378 da README pubblici,
     gli altri dalla documentazione e dai test di Mermaid), pixel per pixel, tema scuro; gli undici della valutazione e
     48 casi realistici anche col chiaro:

     | | README pubblici | Mermaid |
     | :--- | :--- | :--- |
     | si disegnavano e non più | 7, tutti rifiutati anche dal parser di Mermaid 12.4.1 | 57, idem (`&lt;&lt;interface&gt;&gt;` nelle classi) |
     | non si disegnavano e ora sì | 21, tutti validi (nomi con `/`, `:`, `*`) | 1 |
     | disegnati da tutte e due, identici | 2 059 su 2 268 | 1 552 su 1 940 |

     Dei 209 pubblici diversi, 127 sono ER: il pallino dello *zero* ora è vuoto invece che del colore dei nodi, scelta
     della libreria. Gli altri 82 differiscono di poco: 79 flowchart di frazioni di pixel alle frecce, due sequenze e
     una classe. Fra i test di Mermaid si vedono correzioni: cilindri `handDrawn` che erano blocchi bianchi, classi con
     generici annidati, ER con relazioni dentro un gruppo, i colori dei temi scritti nel sorgente. **Tempi** (Linux,
     release, mediane di 3 giri alternati, dal sorgente ai pixel):

     | | 0.10 | 0.13.1 |
     | :--- | :--- | :--- |
     | gli undici diagrammi piccoli | 4,0–10,2 ms | 3,7–9,3 ms |
     | flowchart di 100 nodi e 140 archi; albero di 200 nodi | 262; 290 ms | 159; 110 ms |
     | 40 classi; 40 tabelle ER; 50 stati | 157; 597; 176 ms | 117; 225; 112 ms |
     | classi, stati e journey da 64 KB | fermati a 4 s | disegnati in 1,1; 0,9; 1,7 s |

     66 casi ostili (errori di sintassi, tipi non supportati, annidamenti di migliaia di livelli, 64 KB per tipo):
     nessun panic, nessun processo caduto, il motivo sotto il codice; dove il limite di 4 s scatta, il disegno si ferma
     entro 30 ms (visto in debug a macchina carica: in release nessuno dei casi ci arriva più). **Binario** release
     Linux: 103,93 → 105,97 MB (80,53 → 82,03 senza simboli), di cui 0,68 MB (0,60) `rough-svg`. Compilazione dei test
     da zero: 15 e 14 minuti, con altro lavoro sulla macchina. `scripts/third_party_licenses.sh` raccoglie ora le note
     di tutti i crate `merman-*` e `dugong*`: la libreria si è divisa e quelle di `merman-render` non bastavano più
     (quelle di Dagre, graphlib, DOMPurify e sanitize-url mancavano già prima). **Suite**: Windows 3 554
     superati, 0 falliti; Linux 3 674 e 1 fallito, il test instabile dell'editor (voce sua, sotto), passato nel giro
     prima. **Non misurato**: macOS, dove la suite gira sulla CI dopo il push; i tempi di disegno su Windows. **Trovato,
     c'era già** (riga **Differs** di `diff.mermaid-diagrams`;
     `docs/spec/roadmap.md`, *Not planned*, con il suo «Done when»): passare dal disegno ai pixel non ha limite di tempo
     (35 s per un `gitGraph` da 64 KB, uguale con le due versioni); un tipo non supportato, più di 500 archi e una
     formula `$$…$$` sono rifiutati con le parole della libreria (*enable the … Cargo feature*); cinese, giapponese,
     coreano, arabo ed emoji sono quadratini vuoti.
  5. ✅ I6 e I7, il resto, fatto il 23/12/2026. Il controllo di fiducia legge i sottomoduli come git, in ogni caso, e non
     scarica niente. Un repository annidato con comandi suoi si conosce dall'apertura (`trust_nested.rs`: ogni cartella
     elencata una volta, su un thread) e nessun git ci entra come sottomodulo prima della domanda. Deciso da Matteo il
     23/12: *Fetch* lo salta e lo dice nella barra di stato; per il resto torna *Trust This Repository?*, e *Don't Open*
     chiude il repository lasciando il ramo dov'è. *Fetch* e *Pull* sono in due tempi in ogni repository non fidato (prima
     il repository, poi i suoi sottomoduli) e portano gli stessi commit di git (`ordinary_submodules.rs`); con
     un annidato che esegue comandi il pull va a passi, confrontato con `git pull` su 616 casi (`pull_steps_as_git.rs`).
     Coperti: *Fetch All*, *Pull* in ogni modo, *Pull From*, il fetch di un remoto, di un tag e della storia intera, le pull
     request. **Misure** (`bench_fetch_submodules`, nuovo, mediane prima → dopo; stessi processi git ovunque):

     | | Linux, release | Windows, debug |
     | :--- | :--- | :--- |
     | *Fetch* senza novità, 20 sottomoduli | 13,0 → 13,1 ms | 451 → 450 ms |
     | *Fetch* con 5 sottomoduli cambiati su 20 | 84,2 → 83,3 ms | 2,13 → 2,23 s (+5 %) |
     | *Fetch* con 20 cambiati su 100 | 281 → 276 ms | non misurato |
     | Checkout, 20 sottomoduli | 48,0 → 48,0 ms | 1 131 → 1 134 ms |
     | Refresh con l'indice cambiato, 100 000 file | 72 → 73 ms | non misurato |

     La ricerca degli annidati costa un elenco per cartella, una volta per apertura: con 200 000 cartelle un'azione
     premuta subito dopo l'apertura aspetta 0,4 s su Linux e 4 s su Windows, poi niente. Due contro-revisioni: la prima
     ha trovato altre tredici strade (il controllo prevedeva dagli argomenti dei comandi), la seconda, sul controllo
     rifatto, nessuna. **Non provato**: macOS (CI dopo il push).

     **Completato lo stesso giorno**, dopo il controllo della regia: ciò che la ricerca e il controllo non riescono a
     guardare per intero non vale più come vuoto, su Windows si seguono le giunzioni, e una cartella di un altro utente
     non fa domande. Tre giri di contro-revisione sulla parte cambiata, tutto corretto. Sapere se un repository è fidato
     costa 0,03 ms su Linux e 0,17 ms su Windows per comando git: con un repository fidato *Fetch*, refresh e checkout
     restano nella variazione delle misure. 10 000 giunzioni aggiungono alla prima azione dopo l'apertura 0,7 s, 1,6 s se
     portano fuori dal repository.
  5b. I5, il resto (stessa voce), in un commit suo: *Check Out Pull Request* con la CLI del servizio e *Update Submodule*
     non cancellano più la cartella di un repository annidato dove il commit d'arrivo ha un file. Deciso da Matteo il
     23/12/2026: è una perdita di dati nota, e il criterio 1 della 1.0 non ne ammette. **Fatto quando** tutti e due
     rifiutano come un checkout, con un test ciascuno. **Fatto il 24/12/2026**, con i due test instabili di Windows (voci
     loro). git 2.35.8, 2.39.5, 2.45.4 e 2.56 cancellano in ogni forma di `git submodule update`, e anche nel checkout,
     nel `reset --keep` e nel pull con `submodule.recurse`: coperti tutti. Per le pull request si chiede il commit alla
     CLI stessa; se non lo dice o non arriva, il checkout lo fa git. **Tempi** (600 sottomoduli già al loro commit, oltre
     a git): senza `--recursive` 2 → 27 ms su Linux e 24 → 229 ms su Windows, dove git ne impiega 5 400; con, 248 → 219 ms
     e 2,3 → 1,8 s. Un comando git, come prima. **Resta fuori**: un commit
     spinto fra il controllo e il fetch della CLI; ciò che fa un comando dell'utente in `submodule.<name>.update`.
     **Allargato da Matteo lo stesso giorno** a merge, pull, rebase, cherry-pick, revert, stash e bisect, in un commit suo:
     voce *Merge, pull, rebase, cherry-pick e bisect sopra un gitlink*, sotto.
  5c. **Le perdite di lavoro trovate dalla caccia del 24/12/2026** (sessione «Caccia alle perdite di dati», provate e
     contro-verificate su `5afaa25b`; c'erano già nella 0.34.1). Decise da Matteo lo stesso giorno, in quest'ordine:
     - il cambio di ramo con un merge, un rebase, un cherry-pick, un revert o una patch fermi è rifiutato, e il messaggio dice
       come uscirne; durante un bisect resta permesso (CHECKOUT-3);
     - *Undo* e *Redo* di un checkout non prendono una cartella per il ramo che non c'è più (UNDO-1);
     - *Commit and push* pubblica il ramo del clic (UIRACE-1);
     - *Stage Hunk* non altera i file non UTF-8: per ora lì è spento, con il motivo (STAGELINES-1);
     - lo strumento di merge esterno non butta le scelte non salvate (ALTRUI-1);
     - il merge tool non sostituisce una risoluzione fatta a mano (CONFLICT-1);
     - un file non tracciato con un nome che comincia per trattino si mostra bene;
     - *Revert* di più commit con lavoro in stage è rifiutato prima di cominciare (ALTRUI-3b);
     - *Remove Worktree* con *--force* e *Prune Worktrees* rifiutano e nominano i commit dei sottomoduli non inviati
       (WORKTREE-1; il dialogo che li elenca prima viene con la fase 6 del piano per radici);
     - *Abort* e *Skip* nominano il lavoro in stage e lo mettono nel Cestino (OPERATION-1);
     - *Discard all* non cancella i file ignorati (DISCARD-1).

     Aggiunte da Matteo lo stesso giorno:
     - *Cancel* durante un hook: su Linux e macOS prima `SIGINT`, con dieci secondi, così un hook come pre-commit rimette le
       modifiche; ovunque si tiene ciò che ha scritto e il messaggio dice dove sono (FORGEHOOKS-1);
     - la finestra *Sparse Checkout* avvisa che i file ignorati delle cartelle tolte vengono cancellati, e rifiuta quando se ne
       andrebbe un repository o un worktree (BIGREPO-1; elenco, domanda e Cestino vengono con la fase 9 del piano per radici);
     - un merge o un pull che git rifiuterebbe è rifiutato prima, dove il rifiuto di git farebbe perdere file (FUZZFILES-2). Solo il
       merge ha questa strada: rebase, cherry-pick, revert e stash rifiutati non toccano niente (git 2.35, 2.39, 2.45 e 2.56).

     - *Cherry-Pick Merge Commit* e *Integrate and Replace* perdevano lo stage come ALTRUI-3b: coperti dalla stessa correzione, con
       un test ciascuno (FUZZREFS-1, USCITE-1);
     - con lo sparse checkout acceso un checkout, *Undo* e *Redo* non scrivono più sopra un file non aggiunto
       (FUZZFILES-1; merge, fast-forward, pull, rebase, cherry-pick, bisect, *Reset Local* e
       *stash apply* vengono con la fase 5 del
       piano per radici);
     - il merge tool con scelte non salvate resta a schermo quando si clicca *Graph*, un commit, o si risponde a una domanda
       estranea (SCIMMIA-1);
     - merge, pull e rebase con autostash non cancellano più un sottomodulo quando il suo commit nuovo è in stage (CINQUEB-1);
       il changelog parla solo dei sottomoduli estratti (CINQUEB-2, solo il testo).

     **Restano fuori**, trovati lavorandoci:
     - ✅ *Update Submodule* su un sottomodulo con un merge fermo lo faceva dimenticare: rifiutato e nominato dalla fase 1
       della 0.36;
     - un merge che git interrompe per una causa che non si può sapere prima (un file bloccato da un altro programma, il disco
       pieno) perde ancora le modifiche di un file *Assume Unchanged*. **Fatto quando** quelle modifiche sono da qualche
       parte dopo l'errore, e il messaggio lo dice. **S**;
     - ✅ *Remove Worktree* rifiutava anche i commit di un ramo di un sottomodulo unito con uno squash e cancellato sul server: con la
       fase 6 il dialogo li nomina e, visti, si procede (01/01/2027);
     - *Cancel* durante un hook `post-commit` lento dice *Cancelled* anche se il commit è fatto. **Fatto quando** il messaggio dice
       che il commit c'è. **S**.

     Un secondo giro piccolo, deciso da Matteo lo stesso giorno sulla verifica indipendente del 5c:
     - *Good*, *Bad*, *Skip* e *Stop Bisect* aspettano un'operazione cominciata durante il bisect e rimasta ferma (V5C-1);
     - nello sparse checkout il ramo locale indietro non è aggiornato sopra un file non aggiunto quando si apre quello remoto
       (V5C-6), né quello di una pull request già aperto;
     - due frasi del changelog che promettevano troppo: *Remove Worktree* e *Commit and Push*.

     `⌘Q` su macOS, che esce senza chiedere del lavoro non salvato, va nei *Known issues*: senza un Mac non si può provare.
     **Fatto quando** ognuna ha un test che fallisce senza la correzione. **M**.
     **Fatto il 24/12/2026**, in sette commit. **Tempi** con 50 000 file in 5 000 cartelle (il solo git → CtrlGit, mediane di 7):

     | | Linux | Windows |
     | :--- | :--- | :--- |
     | Merge normale (nessun processo git in più) | 237 → 251 ms | 1,5 → 1,6 s |
     | Merge con un file *Assume Unchanged* modificato | 294 → 534 ms | 1,3 → 4,7 s |
     | Checkout | 76 → 82 ms | 618 → 687 ms |
     | Commit | 53 → 56 ms | 407 → 407 ms |
     | *Revert* di 2 commit | 150 → 162 ms | 1,2 → 1,5 s |
     | Sparse checkout, metà delle cartelle | 0,94 → 1,1 s | 13,2 → 14,0 s |
     | *Remove Worktree* o *Prune* con 5 sottomoduli | 8 → 16 ms | 114 → 395 ms |
     | La lettura della domanda di *Abort* | 39 ms | 616 ms |

     *Discard all* di 5 000 file modificati e 1 000 nuovi, su Linux: 0,85 → 0,81 s, con un processo git in meno. Un *Cancel*
     normale resta sotto i 21 ms, anche con ssh e Git LFS.
  5d. ✅ La revisione mirata di `v0.34.1..main`, fatta il 25/12/2026, e le sue correzioni, approvate da Matteo lo stesso giorno:
     [`reviews/REVISIONE_MIRATA_0.35.md`](reviews/REVISIONE_MIRATA_0.35.md) dice per ogni punto l'esito e il commit. Corretti il
     bloccante B1 (un rebase interrotto a metà spegneva ogni checkout, e *Abort* non lo chiudeva), I1, I3–I9, i minori 1–6 e il
     13. Fuori **I2**: la correzione provata non ha retto alla sua contro-revisione, e il limite è detto nella guida e nei
     *Known issues* (voce *I minori della revisione mirata della 0.35*, sotto, numero 23).
  6. ✅ La release da GitHub Actions, con gli installer macOS: la 0.35.0 è uscita il 25/12/2026 con 12 pacchetti (voce *CI e
     release di nuovo su GitHub Actions*, sezione 4). **Resta** la PR #21 di Dependabot (`libc` 0.2.192), arrivata dopo.

  **Fatto quando** la 0.35 è uscita da Actions con tutto questo e le PR di Dependabot sono unite o chiuse. **M**.

- [ ] **I resti del passo 5c, dopo la 0.35** (verifica indipendente del 24/12/2026; V5C-3 e V5C-5 chiusi con la
  fase 1 della 0.36, V5C-4 con la fase 2):
  - ✅ *Remove Worktree* e *Prune Worktrees* non vedevano un commit di un sottomodulo fatto fuori da un ramo e poi lasciato
    (V5C-2): con la fase 6 (01/01/2027) è nominato, e uno rifatto con *amend* no. **Resta** il caso stretto di un commit registrato dal
    progetto e poi rifatto con *amend* nel sottomodulo: un ramo del progetto lo registra ancora e il dialogo non lo nomina. **Fatto
    quando** è nominato. **S–M**;
  - `Esc` in un campo di testo accanto al merge tool lo chiude e butta le scelte non salvate (V5C-7). **Fatto quando** lì `Esc`
    lascia solo il campo, e con il merge tool a fuoco chiude come oggi. **S**;
  - una pull request aperta da `gh`, `glab` o `az` in uno sparse checkout non è guardata prima, e può scrivere sopra un file non
    aggiunto (trovato correggendo V5C-6). **Fatto quando** il file resta ed è nominato, anche quando il servizio non risponde.
    **S–M**;
  - con un rebase o una serie di commit fermi e un bisect avviato dopo, da un terminale, *Continue* è ancora offerto e li porta
    avanti sul commit in prova (trovato correggendo V5C-1). **Fatto quando** *Continue* e *Skip* aspettano la fine del bisect, con
    il motivo. **S**;
  - due casi con più passi da un terminale (trovati correggendo V5C-1): un rebase fermo prima del bisect e un merge cominciato
    durante, dove il rifiuto nomina il rebase e non il merge; un bisect avviato di nuovo sopra una serie di cherry-pick ferma, che
    *Continue* porta poi sul ramo di partenza. **Fatto quando** il rifiuto nomina l'operazione che ferma il bisect, e la serie resta
    dove era cominciata. **S**;
  - dopo un *Continue* durante un bisect, *Good* e *Bad* riguardano il commit appena fatto, non quello in prova: con *Good* su una
    correzione che funziona git non va più avanti, resta solo *Stop Bisect*, e la vista può dire *First bad commit* per il commit
    sbagliato (come git; la guida lo dice). **Fatto quando** la scheda distingue i due commit e la risposta va a quello in prova.
    **S–M**.
- [ ] **I minori della revisione mirata della 0.35** (25/12/2026; numeri e prove in
  [`reviews/REVISIONE_MIRATA_0.35.md`](reviews/REVISIONE_MIRATA_0.35.md), *Minori*; i numeri 1–6 e il 13 sono chiusi nella 0.35, il 25 con la fase 1 della 0.36;
  23–26 vengono dalle correzioni). Nessuno perde lavoro, tranne i tre detti:
  - 7. *Remove Worktree* e *Prune Worktrees* nominano come mai inviati commit già inviati quando il sottomodulo è un clone *shallow* di un
    solo ramo, o dopo un push verso un riferimento che non è un ramo; con la fase 6 (01/01/2027) non fermano più la rimozione. **Fatto
    quando** non sono nominati, o il dialogo dice il motivo vero. **S–M**;
  - 8. *Abort* e *Skip* in uno sparse checkout rifiutano per un file tolto dall'indice e rimasto su disco, dove git riesce.
    **Fatto quando** riescono e il file resta. **S**;
  - 9. nel merge tool un `<<<<<<<` dimenticato accanto a un conflitto ancora intero fa sparire il testo scritto a mano quando
    si sceglie un lato (**perde lavoro**, ma si vede prima di salvare). Con CONFLICT-3, fase 8 del piano per radici. **Fatto
    quando** il testo resta nell'*Output*, anche con `=======` e con diff3. **S–M**;
  - 10. la domanda di *Abort* elenca come lavoro dell'utente un file rinominato da un lato e modificato dall'altro, che ha unito git
    (`am`; con git 2.39 anche rebase). **Fatto quando** non è nominato né messo nel Cestino. **S–M**;
  - 11. *Abort* di un merge fatto da terminale con `-X ours` può togliere un file in stage senza nominarlo (**perde lavoro**).
    **Fatto quando** è nominato e va nel Cestino, o la domanda dice che non può saperlo. **S–M**;
  - 12. *Cancel* aspetta dieci secondi un hook che ha avviato programmi in sottofondo dalla shell, senza dire perché. **Fatto
    quando** la barra dice che aspetta l'hook, e un secondo *Cancel* dopo un paio di secondi lo ferma. **S**;
  - 13 (il resto). a Cestino spento la domanda non nomina ancora i file che il commit ignora quando il `.gitignore` cambiato è in
    stage e si scarta solo la lista *Unstaged*, quando è segnato *Assume Unchanged* o *Skip Worktree*, o con le letture in process
    spente (**perde lavoro**, contato ma non nominato). **Fatto quando** li nomina anche lì. **S**;
  - 14. *Resolve Conflicts (1)* non apre il merge tool dopo un clic su *Graph*, e dalla vista *Bisect* non lo apre nemmeno il
    clic sul file. **Fatto quando** lo aprono tutti e due. **S**;
  - 15. ✅ *Remove Worktree* senza *--force* su un worktree con sottomoduli riportava solo l'errore di git: con la fase 6 (01/01/2027) il
    pulsante è spento e dice di spuntare *Force*;
  - 16. un `.git/info/exclude` o un file di esclusioni globale del tipo «tutto tranne» (`/*` e `!/src`) nasconde ogni file
    nuovo, dove git lo elenca. **Fatto quando** la lista è uguale a quella di git, con un test per `/*`, `*` e `*/`. **S–M**;
  - 17. con lo *sparse index*, il diff di un file modificato fuori dalle cartelle scelte è vuoto. **Fatto quando** è quello di
    `git diff`. **S**;
  - 18. un file `binary` solo secondo il `.gitattributes` su disco, o solo secondo quello in stage, ha un diff in stage diverso
    da git. **Fatto quando** sono uguali. **S**;
  - 19. in un clone `--filter=tree:0` con un clone annidato che ha comandi suoi, checkout, pull e stash sono rifiutati chiamando
    *submodule* ciò che non lo è. **Fatto quando** il messaggio dice che la storia non è tutta qui, e *Trust and Open* basta, con
    un test. **S**;
  - 20. le righe **Differs** che mancano in `app.quit`, `merge.into-current`, `rebase.onto`, `conflict.resolve` e `sync.cancel`; la
    riga QA dei tempi del Cestino citati dal changelog; un test della finestra per *Trust This Repository?* a repository
    aperto. **Fatto quando** ci sono. **S**;
  - 21. viste e non approfondite: i rifiuti tagliati nella barra di stato prima della via d'uscita; *Rebasing … onto* che nomina
    un ramo creato durante il rebase; la ricerca degli annidati all'apertura che non guarda *Cancel* (disco di rete che non
    risponde, solo letto). **Fatto quando** ognuna è provata, e corretta o accettata. **S**;
  - 22. le azioni ancora non legate al ramo mostrato al clic (I9, la tabella): commit, *Amend* (riscrive il commit dell'altro
    ramo), fixup e squash, *Pull From…*, *Merge* di un commit dal grafo e trascinando un ramo, *Rebase onto*, reset, fast-forward,
    cherry-pick, revert, *Undo*; e il turno delle scritture nell'ordine dei clic (UIRACE-9), già provato. È la fase 13 del piano per
    radici; *Amend* si può anticipare con la fase 12. **Fatto quando** ognuna rifiuta se il ramo è cambiato, con un test per
    ordine, e un push cliccato dopo un commit parte dopo. **M**;
  - 23. I2: con un clone che ha comandi o hook suoi in una cartella, anche ignorata, merge, pull, rebase e cherry-pick non seguono una
    cartella rinominata, e con `submodule.recurse` un checkout lascia indietro i sottomoduli. La correzione di una condizione,
    provata, non ha retto alla sua contro-revisione. **Fatto quando** quei comandi danno ciò che dà git, e la correzione passa una
    contro-revisione sua. **M**;
  - 26. `SidebarAction::MergeBranch` non è più emessa da nessun menu: resta il suo codice, usato solo dai test. **Fatto quando**
    non c'è più e i test passano dalla voce vera. **S**.
- [ ] **La 0.36: ciò che perde lavoro in un gesto comune, e la ricerca corretta** (decisa da Matteo il 24/12/2026, al posto
  dei sei passi del giorno prima: la 1.0 non ammette perdite di dati note). È il blocco A1 di
  [`reviews/PIANO_PER_RADICI.md`](reviews/PIANO_PER_RADICI.md), che dice per ogni fase che cosa cambia, i difetti che chiude
  e i primi test:
  1. ✅ un merge o un rebase fermo non si chiude per sbaglio: fatta il 25/12/2026 (decisione D32);
  2. ✅ un'azione interrotta a metà rimette le modifiche, o dice dove sono: fatta il 25/12/2026
     ([studio](reviews/STUDIO_FASE2_0.36.md)); restano BIGREPO-8 e LFS-3, qui sotto;
  3. ✅ chi scarta o riscrive si ferma se non ha potuto leggere: fatta il 26/12/2026; i resti qui sotto;
  4. ✅ lo stage di righe non cambia un byte che non hai scelto: fatta il 27/12/2026 ([studio](reviews/STUDIO_FASE4_0.36.md)); i
     resti qui sotto;
  5. ✅ le perdite che nessuno guarda e nessuna decisione copre: fatta il 27/12/2026 ([studio](reviews/STUDIO_FASE5_0.36.md)); i
     resti qui sotto;
  6. ✅ la ricerca corretta, passo 1 della voce *La storia lunga*, sotto: fatta il 28/12/2026, per ultima, come Matteo ha
     confermato il 27/12 ([studio](reviews/STUDIO_RICERCA_0.36.md)).

  Non ha una data. I difetti trovati
  dopo, dalla caccia fino alla sua fine, hanno già la loro fase nel piano. **Fatto quando** le fasi 1–5 sono unite, ognuna con il suo guardiano, la 6 è unita
  o rimandata qui con il motivo, e la 0.36 è uscita. **L**.
- [ ] **I resti della fase 2 della 0.36** (deciso da Matteo il 25/12/2026):
  - BIGREPO-8 e LFS-3: in un clone parziale senza rete, o con il server LFS irraggiungibile, *Restore*, *Discard* e *Hard Reset*
    lasciano i file vuoti o li tolgono (**perde lavoro** a Cestino spento, dopo la domanda *This cannot be undone*). **Fatto
    quando** le versioni che mancano sono scaricate prima di toccare un file, e se non arrivano l'azione è rifiutata senza
    cambiare niente. **M**.
  - *Continue* di un rebase ucciso fra le due liste di git subito dopo un `exec` o un `break` (con git 2.39 anche in un rebase con
    merge o rami impilati) lascia fuori un passo senza dirlo: è una finestra di pochi microsecondi, e lo stato è uguale a quello
    di chi ha tolto il passo a mano. **Fatto quando** è riconosciuto, o la domanda dice che un passo può mancare. **S–M**;
  - uno stash con una modifica solo in stage, tolta poi dai file, e il ramo andato avanti su quel file: se la parte in stage non si
    può rimettere, CtrlGit applica il resto e toglie lo stash (**perde lavoro**, resta in *Find dropped stashes*; c'era già prima
    della fase 2, trovato dalla contro-revisione). **Fatto quando** lo stash resta, ed è detto. **S**;
  - due commit fatti dallo stesso script nello stesso secondo, con lo stesso titolo e sugli stessi file, il primo corretto con
    *amend* prima che git fosse ucciso nel secondo: *Continue* lascia fuori il secondo. **Fatto quando** è riapplicato. **S**;
  - un rebase finito del tutto, ucciso mentre git cancella `rebase-merge/`: se `done` o `git-rebase-todo` mancano e `head-name` c'è
    ancora (l'ordine in cui spariscono non è garantito), CtrlGit non lo riconosce come finito, con o senza un ramo. *Continue* non
    va, e *Abort* disfa il rebase e toglie dai file le modifiche appena rimesse (**perde lavoro** a Cestino spento; la domanda le
    nomina, e a Cestino acceso vanno lì). Trovato dalla regia, una volta su 150 con `kill -9` e `HEAD` staccato; lo stato è
    ricostruito togliendo quei file a mano, e quello esatto del suo caso resta da rifare. **Fatto quando** è riconosciuto senza
    quelle liste, dal reflog, e *Continue* lo chiude con le modifiche nei file. **S**.
- [ ] **I resti della fase 3 della 0.36** (trovati lavorando il 26/12/2026, nessuno corretto):
  - il file del ramo (o `packed-refs`) è sparito e il repository non ha la cartella `logs` (tolta, o con
    `core.logAllRefUpdates=false`): un ramo perso si legge uguale a uno senza commit, anche per git, e *Discard all changes* toglie
    dalla cartella anche i file committati (**perde lavoro** a Cestino spento, come prima della fase). Trovato dalla regia
    danneggiando a caso i file di git: 4 volte su 4 senza `logs`, nessuna con i log. **Fatto quando**, se l'indice ha file e il
    repository ha altri rami o commit, la domanda dice che il ramo può essere perso e che i file committati se ne andrebbero, senza
    rifiutare un ramo orfano vero. **S–M**;
  - ✅ *Merge* e *Pull* con il file del ramo rovinato sono rifiutati prima, con la frase degli altri, e un ramo rovinato è detto sopra
    il grafo, non mostrato come *detached*: fatti il 29/12/2026 con la fase 11 del piano per radici, nella 0.37;
  - in un clone *shallow* un pull con rebase di un ramo il cui upstream è un altro ramo (`topic` su `origin/main`), con l'antenato
    comune oltre il taglio, riapplica il commit del taglio con tutti i suoi file, come git. Un file tolto dall'altro ramo torna, in silenzio. *Rebase* e l'editor lo rifiutano già. **Fatto quando** lo rifiuta
    anche il pull, dopo il fetch. **S**;
  - un `config.json` di una versione che teneva i token nel file, con un valore del tipo sbagliato fra gli account: al primo avvio
    i token non passano nel portachiavi e sono tolti dal file (c'era già prima). **Fatto quando** passano, o il file resta com'è. **S**;
  - un server rinominato una lettera alla volta, passando per il nome esatto di uno che il file aveva perso, ne prende il posto nel
    portachiavi. **Fatto quando** il nome si salva quando si lascia il campo. **S**;
  - la patch esportata del commit dove si ferma un clone *shallow* aggiunge tutti i suoi file, come quella di git (provato con `git
    format-patch`, non da CtrlGit). **Fatto quando** è rifiutata come gli altri, o lo dice. **S**;
  - un file con un `�` vero nel nome accanto a uno dal nome non UTF-8 che si legge uguale: le azioni sul primo sono rifiutate (giusto,
    non si distinguono), ma la frase dice che il suo nome non è UTF-8. **Fatto quando** dice che un altro file si legge uguale. **S**.
- [ ] **I resti della fase 4 della 0.36** (trovati lavorando il 26 e il 27/12/2026, nessuno corretto):
  - migliaia di blocchi scelti insieme sono lenti, come prima: con 15 000 blocchi in 300 000 righe `git apply` impiega 32 s su Linux e
    60 s su Windows, sul thread del lavoro. La stessa modifica in un blocco solo: 0,12 s. **Fatto quando** 15 000 blocchi vanno in stage
    in meno di un secondo. **S–M**;
  - un file rinominato fuori da git e aggiunto con `git add -N`: righe e blocchi sono rifiutati, con la frase di git (*patch does not
    apply*); si usa *Stage* del file. **Fatto quando** funzionano, o sono spenti con il motivo. **S**;
  - un file con un nome non UTF-8 (Linux): righe e blocchi sono rifiutati, come prima. **Fatto quando** il nome arriva a git com'è. **S**,
    con gli altri nomi non UTF-8;
  - con un git prima della 2.38 *Apply This File from Stash* può ancora prendere un blocco uguale. **Fatto quando** il git più vecchio
    provato è la 2.38. **S**;
  - *Stash Staged Changes Only* e *Apply This File from Stash* prendono ancora il blocco sbagliato in pochi casi generati (5 su 1 500 e 2
    su 1 507), dove il file ha copie dello stesso blocco modificate dopo; in 2 di quei 5 lo faceva già git. **Fatto quando** quei casi sono rifiutati. **S–M**;
  - lo stesso *Stash* rifiuta quando la modifica in stage è già stata annullata sul disco, o accanto c'è una copia della riga vicina (circa
    1 caso su 100): niente è toccato, e il messaggio dice come uscirne. **Fatto quando** riesce senza lasciare indietro una riga spostata. **S**;
  - un file con filtri (`filter=`, `ident`, `working-tree-encoding`) e CRLF nell'indice: ogni file copia l'indice, circa 0,4 s con 500 000
    file. **Fatto quando** la copia è una sola. **S**;
  - un secondo clic veloce su un altro blocco, prima che il diff si rilegga, a volte è rifiutato senza motivo (25 su 1 121 su file veri della
    storia di CtrlGit): niente è toccato e il diff si rilegge. **Fatto quando** sono meno di 1 su 1 000, sempre con nessun blocco sbagliato. **S**;
  - *Discard* e *Unstage* in un file che cresce di continuo sono rifiutati ogni volta se il file non aveva un a capo in fondo, o se si sceglie
    nell'ultimo blocco e una riga nuova è uguale a una sua. **Fatto quando** passano. **S**;
  - se un altro programma toglie una sezione e lascia al suo posto, in quella vicina, la stessa riga alla stessa altezza, *Unstage* (e, dal
    codice, *Discard*) può prendere quella: 1 caso su circa 1 150 generati, il testo è identico a quello dopo un clic giusto. **Fatto quando** è rifiutato. **S–M**;
  - *Stash Staged Changes Only* in un file di 300 000 righe con 10 000 modifiche in stage e altrettante no: circa 8 s, sul thread del
    lavoro. **Fatto quando** è sotto 2 s. **S–M**.
- [ ] **I resti della fase 5 della 0.36** (trovati lavorando il 27/12/2026, nessuno corretto):
  - in uno sparse checkout, una serie di oltre 50 commit, o con un git prima della 2.45, dove uno rinomina la cartella di un file
    non tracciato: git può scriverci sopra (**perde lavoro**). Fino a 50 commit la serie è seguita con `git merge-tree`. **Fatto
    quando** lo è tutta, senza rallentare un rebase lungo. **S–M**;
  - nello stesso caso, un file ignorato che un commit della serie smette di ignorare, e uno con un nome non UTF-8 (Linux): git ci
    scrive sopra (**perde lavoro**, provati, rari). **Fatto quando** sono rifiutati. **S–M**;
  - nello stesso caso, un rebase che rifà i merge, dove un merge del ramo scartava ciò che portava l'altro lato: git lo rifà davvero e
    può scrivere sopra il file (**perde lavoro**, 1 volta su 1 175 soste generate). **Fatto quando** il merge è seguito per intero. **S**;
  - il primo pull in uno sparse checkout, su un ramo senza commit, fa il fetch due volte: un remoto senza credenziali salvate può
    chiederle due volte. **Fatto quando** è uno. **S**;
  - *Test Patch Cleanliness* rimette ancora sul disco un file cancellato a mano in 1 patch generata su 250. Niente è perso, e la causa non è
    trovata. **Fatto quando** non tocca il disco. **S**;
  - un checkout che mette da parte le modifiche è rifiutato quando al posto di un sottomodulo c'è un file già in stage, che lo stash
    salverebbe. Niente è perso, c'era già nella 0.35. **Fatto quando** passa. **S**;
  - *Discard* e *Restore* di più righe, quando una è un file al posto di una cartella e un'altra è un file di quella cartella (`s` e `s/t`), anche fuori da uno sparse checkout:
    git rifiuta un nome e l'azione si ferma a metà, con gli altri file nel Cestino e la frase che lo dice. Niente è perso, c'era già nella 0.35
    con la stessa frequenza (30 su 1 031 scarti generati, tutti con cartelle e file scambiati). **Fatto quando** arriva in fondo. **S–M**;
  - annullando un clone, un file messo a mano con lo stesso nome di uno del commit, prima che git lo scriva, è tolto con gli altri
    (**perde lavoro**, provato, molto raro). **Fatto quando** resta. **S**;
  - accendere lo sparse checkout toglie il segno *Skip Worktree* ai file delle cartelle tenute, senza dirlo: le modifiche restano,
    ma *Stage all* le prende. **Fatto quando** è detto alla fine. **S**;
  - con `submodule.recurse`, un file *Skip Worktree* cambiato dentro il sottomodulo che si sposta: il checkout è
    rifiutato anche se git lo lascerebbe com'è. Niente è perso. **Fatto quando** passa. **S**;
  - con `core.protectNTFS` spento *Stash* rifiuta ancora `git~1`, che git allora accetta. **Fatto quando** la guarda. **S**;
  - *Prune LFS Cache* con il server che non risponde non cancella niente, ma dice solo che ha finito. **Fatto quando** dice che
    non ha avuto risposta. **S**;
  - due repository che tengono i file LFS nella stessa cartella (l'opzione *storage* di Git LFS): la pulizia di uno può toccare i file che solo l'altro usa; ciò che il server non ha
    resta (letto, non provato). **Fatto quando** è rifiutata o li conta. **S**;
  - solo nei test: sette prove dell'interfaccia chiedono a git l'indice o l'ultimo commit mentre l'app sta ancora lavorando. Con `.git/config` la stessa attesa
    fa cadere un test su Windows ogni tanto («Permission denied», corretto in `b0d9c8b3`); con l'indice non è provato. **Fatto quando** aspettano
    prima l'app. **S**;
  - CINQUEB-3 e CINQUEB-4: nelle loro voci, più sotto.
- [ ] **I resti della rilettura mirata della 0.36** ([`reviews/REVISIONE_MIRATA_0.36.md`](reviews/REVISIONE_MIRATA_0.36.md), 28/12/2026; niente si
  perde, salvo dove è detto):
  - b3. *Discard All* dice «was saved while the discard ran» di un file che nessuno ha salvato, quando un `.gitattributes` nuovo ne cambia la lettura:
    il file resta com'è e un secondo *Discard All* lo pulisce. **Fatto quando** la frase dice che cosa è successo. **S–M**;
  - b4. *Commit*, *Discard* e *Unstage* rifiutati su un ramo senza commit in tre forme che git accetta (`HEAD` scritto da un altro programma senza a capo
    finale; un ramo orfano con un suo registro; `HEAD` su un nome fuori da `refs/heads/`). Il messaggio dice come uscirne. **Fatto quando** passano, e un `HEAD` tagliato resta rifiutato. **S**;
  - b5. *Restore* di più file in uno sparse checkout si ferma su uno fuori dalle cartelle già uguale alla versione scelta (c'era già). **Fatto
    quando** lo salta. **S**;
  - c3. con un filtro `clean` che scrive ogni volta byte diversi (una data), *Discard Hunk* è rifiutato a ogni clic con *changed since its
    changes were read*. **Fatto quando** dice il motivo vero, o riesce. **S**;
  - d3. con `fetch.pruneTags` acceso i tag che non stanno su nessun ramo non arrivano più con *Auto-Prune*: CtrlGit spegne `pruneTags`, che in git li scarica
    anche. `tagOpt=--tags` li riporta, ma allora un tag spostato sul server ferma ogni fetch, come nella 0.35. **Fatto quando** arrivano, senza
    quell'errore. **S–M**;
  - d4. un checkout con `submodule.recurse` e 20 sottomoduli che si spostano passa da 3 a 84 processi git, uno dopo l'altro. **Fatto quando** sono letture
    in processo, o in parallelo. **M**;
  - e1. un commit scelto entro 200 ms dall'ultima lettera, con l'imbuto acceso, lascia il posto al primo trovato. **Fatto quando** conta ciò che era
    scelto quando si è scritto. **S**;
  - e2. il confronto di due commit scelti fra i trovati si chiude al primo commit nuovo, a ricerca chiusa (c'era già). **Fatto quando** resta,
    come per uno. **S–M**;
  - a6. in una serie di cherry-pick o revert, dopo un commit fatto a mano in un terminale, *Continue* chiede un messaggio e poi fallisce, e *Skip* anche; dalla
    palette riesce (c'era già). **Fatto quando** *Continue* del pannello riesce. **S**;
  - g3. *Continue Rebase* rifiutato cancella il messaggio appena scritto (c'era già). **Fatto quando** resta nella casella. **S**;
  - g4. *Amend Last Commit…* a una fermata *Edit* non mostra niente, e *Amend* resta acceso dopo, con il messaggio di prima (c'era già). **Fatto quando** porta al
    pannello del rebase, e si spegne quando un'operazione comincia o finisce. **S**;
  - g6. *Pull (Merge)* fermo su un conflitto dice *failed* in rosso (c'era già). **Fatto quando** dice che si è fermato. **S**;
  - h2. con l'imbuto *Reword* è offerto su un commit di un altro ramo, con una frase falsa, e poi rifiutato (c'era già). **Fatto quando** non è
    offerto. **S**;
  - w1. con git 2.39.5 cadono due prove, uguali sulla 0.35.0: un merge rifiutato riporta all'ultimo commit la modifica di un file *Assume Unchanged*
    (`refused_merges.rs`, può **perdere lavoro**) e `reword_encodings.rs`. **Fatto quando** la causa è nota e le prove passano, o QA31 dice il
    limite. **S–M**;
  - un file messo al posto di una cartella di un sottomodulo il cui file è marcato *Assume Unchanged*: con `submodule.recurse` un checkout che sposta il
    sottomodulo ci scrive sopra senza una parola (c'era già; può **perdere lavoro**, forma rara). **Fatto quando** è rifiutato, come senza il marchio. **S**;
  - con `submodule.recurse` un file dal nome non UTF-8 solo cancellato in un sottomodulo ferma il checkout, dove git passa (il resto di d5): *Stash* lì dentro
    lo sblocca. **Fatto quando** passa, guardando il disco con i byte del nome. **S**;
  - *Stash File…* e *Quick Stash File* nelle liste dei file non si spengono con un'operazione ferma: rifiuta il nucleo dopo il clic (letto; c'era
    già). **Fatto quando** sono spenti con il motivo. **S**;
  - *Hard Reset* con il Cestino spento, accanto a un programma che scrive di continuo un file non tracciato lì, può fermarsi a metà con l'errore di git
    (*File exists*, 1 volta su 12 in una prova): il nuovo tentativo c'è solo con il Cestino (letto: c'era già). **Fatto quando** riprova anche lì. **S**;
  - *Stash Staged Changes Only* salva lo stash e poi fallisce con una cartella al posto di un file, o un file al posto di una cartella, che non è in stage, e con un nome
    non UTF-8 tolto dall'indice
    (c'era già). **Fatto quando** lo fa, o è rifiutato prima. **S**;
  - un remoto che scarica anche tag o note, irraggiungibile, fa aspettare il doppio (due tentativi); uno che chiede ogni volta una risposta non toglie i rami
    spariti prima del fetch, e *Prune Stale Branches* li toglie. **Fatto quando** il primo passo non aggiunge attesa. **S–M**;
  - un doppio clic su un'etichetta del grafo entro 50 ms dall'arrivo del puntatore seleziona il commit e basta, dove nella 0.35 faceva il checkout: l'elenco
    delle etichette si sta aprendo lì sotto. **Fatto quando** fa il checkout. **S**;
  - con un git prima della 2.45 (provate la 2.35.8, la 2.39.5 e dalla 2.42 alla 2.44) *Stash Staged Changes Only* di un file binario in stage salva lo stash e lascia il file dov'è: git non
    sa toglierlo (provato con git da solo; c'era già). Niente è perso, e il messaggio lo dice. **Fatto quando** lo fa CtrlGit, o è rifiutato prima. **S**.
- [ ] **I resti della rilettura mirata della 0.37** ([`reviews/REVISIONE_MIRATA_0.37.md`](reviews/REVISIONE_MIRATA_0.37.md), 01/01/2027; c'erano già nella 0.36
  salvo dove è detto):
  - *Continue* (e *Skip*) di un `git rebase -i` cominciato in un terminale non si ferma ai `reword` rimasti: il commit tiene il messaggio di prima e lo stato dice
    *completed*, perché CtrlGit dà a git un editor che non chiede niente. **Fatto quando** si ferma lì e prende il messaggio del pannello (un `reword` nella lista
    diventa `edit`, provato), e a ogni sosta lo stato non dice *completed*. **S–M**;
  - il clic aspetta solo le letture del repository: premuta la pull request #2, ne arriva una in cima e si apre la #3 (solo i dettagli). **Fatto quando** aspettano anche
    loro. **S**;
  - trascinando la barra del grafo fino in fondo, se intanto arriva una lettura le pagine non si caricano fino al rilascio (nuovo, conseguenza del clic che aspetta,
    scelta da Matteo). **Fatto quando** si caricano, o resta così. **S**;
  - nel menu di un commit che il grafo non ha caricato, alla risposta di git *Merge into*, *Rebase onto* e le riscritture spariscono e il menu si sposta di 11–34 punti: qualche clic va
    perso, nessuno fa partire un comando di un'altra voce (14 voci provate). **Fatto quando** restano, spente con il motivo, come *Fast-forward*. **S–M**;
  - il registro degli stash a cui manca l'ultima riga intera: la nota c'è, ma dopo uno stash nuovo se ne va, e lo stash perso non è più nominato (*Find dropped stashes*
    dovrebbe ritrovarlo: non provato). **Fatto quando** *Stash* rifiuta anche lì, o nomina quello perso. **S**;
  - con il dito, al posto del mouse, il rilascio e l'uscita del puntatore arrivano insieme, e la protezione del clic non c'è (solo letto). **Fatto quando** nel fotogramma del
    rilascio il puntatore assente non conta. **S**;
  - con git 2.39.5 e 2.35.8 *Continue* a una sosta *Edit* di `git rebase --signoff` toglie *Signed-off-by*: il pannello mostra il messaggio della lista, non quello di `HEAD`.
    **Fatto quando** resta. **S**;
  - con git 2.39.5 un rebase in cui un comando rimesso in lista segue un `reset` si può solo annullare; git da solo va avanti. **Fatto quando** va avanti. **S–M**;
  - *Continue* di una serie di revert ferma su un commit vuoto dà l'errore di git, che dice di fare *Continue*. **Fatto quando** passa oltre, o dice *Skip*. **S**;
  - `.git/HEAD` che non si può aprire: tutto è riletto a ogni giro, con 16 processi git (15 nella 0.36). **Fatto quando** l'attesa cresce come per le altre parti
    illeggibili. **S**;
  - una cartella di rami che non si può aprire fa sparire i suoi rami senza dirlo: git li salta con un avviso che non arriva. **Fatto quando** la nota la nomina. **S**;
  - un file come `refs/heads/main (Mario's conflicted copy)`, lasciato da un programma di sincronizzazione, svuota il grafo dove la storia la legge git (un clone
    *shallow*, *Git only*); la 0.37 almeno lo dice. **Fatto quando** quel file è nominato e il resto si vede. **S**;
  - un repository senza commit con `HEAD` scritto senza a capo finale è detto rovinato (è b4 della voce sopra, vista dalla nota);
  - con gli stash che non si leggono ogni lettura intera (ogni 10 secondi, poi sempre più di rado fino a 5 minuti, o F5) rifà le linee su un thread anche se niente si è mosso, e le linee di uno
    stash che sta anche su un ramo perdono il tratteggio per un momento (nella 0.36 la finestra si fermava). **Fatto quando** le righe uguali tengono le loro linee. **S–M**;
  - con due commit scelti e uno non caricato, il menu dice *Drop 2 Commits…* ma *Cherry-Pick 1*, *Revert 1* e *Copy 1*. **Fatto quando** contano gli stessi. **S**;
  - con `log.follow=true` nella configurazione di git il filtro per cartella segue le rinomine, dove la scheda promette di no, e perde lo stash che tocca il file.
    **Fatto quando** c'è `--no-follow`. **S**;
  - il commit interno di uno stash, cercato dal suo codice, è contato come se il grafo lo mostrasse. **Fatto quando** è detto fuori dal grafo. **S**;
  - `packed-refs` riscritto nello stesso istante e con la stessa grandezza non si nota fino a F5 (visto una volta, con la data forzata). Si accetta, se non capita;
  - arrivando commit, il grafo può scorrere di lato verso il pallino di un'altra riga, con molte corsie (solo letto, estetico). **Fatto quando** segue la riga. **S**;
  - la *Git Console* è rossa appena si apre un repository con commit firmati con chiavi SSH, su un computer senza `gpg.ssh.allowedSignersFile`: git verifica le firme, riesce, e avvisa
    che quel file manca. **Fatto quando** quell'avviso non conta fra gli errori, e il segno della firma nel grafo dice che cosa manca. **S**;
  - una modifica fatta fuori si vede dopo 5 secondi al più, subito se la finestra torna in primo piano: CtrlGit sorveglia solo la cartella Git, e i file li rilegge a tempo.
    Toglierlo vuol dire sorvegliare tutte le cartelle di lavoro: su Windows e macOS una sorveglianza sola, su Linux una per cartella (circa 6 000 nel kernel, con un limite del
    sistema), saltando quelle ignorate perché una compilazione non faccia rileggere di continuo. **M**, da decidere; accorciare il giro a 2 secondi è **S**, e costa più del
    doppio delle letture a riposo;
  - con `HEAD` staccato, anche a una sosta di un rebase, la *Git Console* conta fra gli errori ogni `git symbolic-ref --quiet HEAD`, che risponde 1
    proprio per dire «staccato» (visto il 01/01/2027 nella prova di aggiornamento; c'era già nella 0.34.1). **Fatto quando** quella risposta non conta. **S**;
  - non provati: l'installatore di Windows sopra una 0.34 installata, e i token salvati nel portachiavi passando dalla 0.34 alla 0.37 (i nomi delle voci
    nel codice sono gli stessi). **Fatto quando** un PC aggiornato li ha ancora;
  - su Windows da provare: il clic che riporta la finestra in primo piano, un worktree mosso in un terminale (`git checkout --detach`), `HEAD` o il registro degli stash
    tenuti aperti da un altro programma.
- [ ] **Gli altri blocchi del piano per radici** ([`reviews/PIANO_PER_RADICI.md`](reviews/PIANO_PER_RADICI.md), fasi 6–16):
  A2, il resto di ciò che si perde (con i file ignorati: Matteo ha riaperto il 24/12/2026 la decisione del 05/12, si chiede
  con i nomi e si mette nel Cestino, fase 9), e B, la finestra dice il vero. Quando: *L'ordine del lavoro*, punti 2 e 4; ✅ la fase 11
  è fatta il 29/12/2026, nella 0.37 ([studio](reviews/STUDIO_NON_LETTO_0.37.md)), prima dei passi 2–6 della storia lunga. Restano fuori dal piano
  quindici difetti, elencati lì, da correggere o accettare per iscritto (punto 5). **Fatto quando** ogni fase è unita o
  ha qui il motivo per cui non si fa. **L**.
- [ ] **I resti della fase 6 del piano per radici** (01/01/2027, [studio](reviews/STUDIO_FASE6_0.38.md)). Nessuno perde lavoro in silenzio:
  - un pull con rebase che si ferma su un conflitto non dice i commit già pubblicati che il ramo remoto non ha più: lo dice solo quando finisce.
    **Fatto quando** li nomina anche il messaggio del conflitto, o quello di *Continue*. **S**;
  - ✅ un commit tolto con un *Reset* dentro un worktree è contato a parte nel dialogo di *Remove Worktree* (02/01/2027);
  - dopo un pull con rebase, un commit pubblicato che il remoto ha cambiato tenendone data e titolo non è detto: se ne ha tolto un file, il file sparisce
    senza una parola (il Reflog ha il commit). **Fatto quando** il messaggio dice che la versione del remoto ha sostituito la propria. **S**;
  - un pull con rebase da un ramo che nessun `remote.<nome>.fetch` porta qui non dice i commit che ha lasciato fuori: git non ne tiene il reflog. **Fatto
    quando** è detto, o la scheda resta a dirlo. **S**;
  - in un rebase su nessun ramo sono ancora avvisati come lavoro un commit tolto di proposito, uno rifatto a mano con `git commit` a un conflitto, e uno fuso
    da un *fixup* che si è fermato su un conflitto: il reflog non li distingue. **Fatto quando** non lo sono, o si decide di lasciarli. **S–M**;
  - il lavoro fatto dopo `git switch --detach <ramo>`, se poi quel ramo è rebasato da lì con un suo *fixup*, unito e cancellato, è solo contato, non avvisato: il
    reflog lo scrive come lo *squash* dell'utente. **Fatto quando** è avvisato. **S–M**;
  - in un sottomodulo di un worktree, o in un clone che si cancella, le versioni sostituite con *amend* o tolte con un reset non sono contate, come lo sono
    quelle del worktree. **Fatto quando** lo sono. **S**;
  - un commit portato con un cherry-pick su un altro ramo è ancora nominato con il suo vecchio id. **Fatto quando** chi ha lo stesso contenuto altrove non è
    nominato. **S–M**;
  - il reflog di un ramo remoto non è nella vista *Reflog*: la frase di *Find Lost Commits* dà il comando. **Fatto quando** si sceglie dall'elenco. **S**;
  - i pulsanti che si spostano quando arriva una lettura (02/01/2027): corretti dove chi conferma è già acceso mentre legge (eliminare più rami, i
    tag, togliere un remoto). Restano il *Cancel* delle altre domande che leggono, la casella *Also delete branch…* di *Remove Worktree*, e *Apply
    Patch*, dove l'esito di *Test Patch Cleanliness* spinge giù i due pulsanti: un clic in quell'istante va a vuoto. **Fatto quando** una risposta aspetta
    che il mouse sia rilasciato, come fa già un refresh (`Press::is_on` in `app/messages.rs`), o ha il suo posto. **S**;
  - *Delete All Branches on Commit* senza *Force* dice «Nothing will name it» anche dei rami che `git branch -d` rifiuterà e terrà. **Fatto quando** la frase
    segue la casella. **S**;
- [ ] **I resti della fase 7 del piano per radici** (02/01/2027, [studio](reviews/STUDIO_FASE7_0.38.md)):
  - uscendo, il programma aperto nel terminale di CtrlGit (un editor, un comando) è chiuso senza domanda (DOMANDE-9): è un altro meccanismo, riconoscere che
    cosa gira in una shell su ogni sistema, e una domanda in più all'uscita. La guida, la scheda `app.quit` e le impostazioni ora lo dicono. **Fatto quando**
    l'uscita lo chiede e nomina il programma, e con la shell ferma al prompt non chiede niente, su Linux, macOS e Windows; oppure Matteo decide
    di lasciarlo così. **M**;
  - due CtrlGit sullo stesso repository: se uno fa *Clear History* mentre nell'altro c'è nella casella un messaggio già nella cronologia (di un commit
    rifiutato), alla chiusura quel messaggio non è riscritto nel file. **Fatto quando** lo è. **S**;
  - i testi scritti nei dialoghi (*Reword*, il messaggio di un tag, di uno stash o di uno *squash*, una pull request) si perdono ancora se git rifiuta: è la fase 15. Il
    guardiano `tests/written_texts.rs` li conta, e il conto può solo scendere.
  - *Overwrite* del merge tool (il file cambiato da un altro programma) non tiene la risposta sul Cestino del momento del clic, come fanno le azioni vicine: con
    l'impostazione spenta mentre il lavoro aspetta in coda, quel cambiamento è coperto senza una copia. **Fatto quando** la tiene (`with_the_bin_as_asked`). **S**;
  - *Use current* o *incoming version* di un file che manca dal disco: se un altro programma lo crea negli stessi microsecondi in cui parte l'azione, passa per il lato
    scelto (trovato rileggendo la correzione del Cestino letto due volte, 02/01/2027). **Fatto quando** vale solo per un file che c'era al confronto. **S**;
  - il messaggio di un tag, di uno *squash* e del primo commit di un repository creato da CtrlGit, quello di uno stash e la prima riga di un *reword* di un commit più
    vecchio vanno ancora a git sulla riga di comando: oltre circa 32 000 caratteri su Windows (128 KB su Linux) sono rifiutati, come lo era il messaggio del riquadro del
    commit fino al 02/01/2027. **Fatto quando** i primi tre passano da un file (`whole_files::MessageFile`), e per gli altri due, che in git non hanno `-F`, uno stash
    troppo lungo è rifiutato prima di partire con il limite detto e la riga del reflog del *reword* è accorciata. **S**;
  - un messaggio oltre 10 000 byte è in un file della cartella Git (`ctrlgit-message-<pid>-<n>`) mentre git fa il commit. Se CtrlGit si chiude in quel momento il file resta,
    nessuno lo toglie, e se poi un hook rifiuta è l'unica copia di un messaggio oltre 64 KB, mentre la domanda alla chiusura dice che è perso. **Fatto quando**
    all'apertura del repository un file lasciato così è nominato se il suo messaggio non è in un commit, e tolto se c'è. **S**;
- [ ] **I resti della fase 11 del piano per radici** (0.37, trovati lavorando il 29/12/2026, nessuno corretto):
  - la domanda *Trust This Repository?* può dire solo «settings (could not be read)», senza il perché: è una lettura a parte, prima
    che il repository si apra. Così anche con `.git/HEAD` vuoto: si ferma a quella domanda, senza la nota sopra il grafo. **Fatto quando**
    dice quale file e il motivo del sistema o di git. **S**;
  - ✅ un commit che manca nella storia (un disco rovinato): si vedono i commit fino al buco e gli altri rami, e una nota lo nomina
    (30/12/2026, con il passo 2 della storia lunga). Dove legge git si perde anche il commit appena sopra il buco;
  - ✅ con i rami che non si leggono, chi esce dalla ricerca a imbuto ritrova la storia di prima (30/12/2026, idem);
  - un sottomodulo il cui stato non si legge non ha segni nella barra laterale, come uno pulito. **Fatto quando** la sua riga lo dice.
    **S**;
  - con uno *sparse index*, quando CtrlGit ha scelto `git status` perché più veloce, un indice tagliato a metà può mostrare cancellazioni
    false fino alla lettura di controllo dopo (letto nel codice, non provato); lo stesso con *Read backend: Git only*, dove si vede ciò che
    dice git. **Fatto quando** la somma in fondo all'indice è guardata anche lì, misurandone il costo. **S**;
  - i dettagli di un commit i cui file non si leggono lo mostrano senza file. **Fatto quando** lo dicono. **S**, con la fase 16;
  - fuori da ciò che la finestra mostra, il guardiano `tests/unread_reads.rs` conta per ogni file le letture il cui errore è scartato, con
    una ragione per file: non sono state guardate una per una. **Fatto quando** ognuna ha la sua ragione o passa l'errore. **M**.
- [ ] **Il confine di sicurezza** (25/12/2026): cinque difetti della [caccia](reviews/CACCIA_PERDITE_DATI_0.35.md), EDITOR-2,
  PICKAPPLY-5 e WINDOWS-1 (medi), ALTRUI-10 e RESTOREFILE-14 (bassi), con CINQUEB-5 (fase 5), WINDOWS-2 (tolto dalla fase 11) e le strade delicate dei casi 4 e 5 dei
  [difetti di altri client](reviews/DIFETTI_DI_ALTRI_CLIENT_2026-12.md). Il repository è pubblico: qui ci sono solo i numeri, i
  dettagli e le correzioni proposte sono sul nodo Linux, fuori dal repository. Un lavoro suo (*L'ordine del lavoro*, punto 5). **Fatto
  quando** ognuno è corretto, con un test che entra nel repository dopo l'uscita della release che lo corregge, e la sua
  scheda torna nel documento della caccia. **M**.
- [ ] **I casi trovati leggendo i difetti di altri client**
  ([`reviews/DIFETTI_DI_ALTRI_CLIENT_2026-12.md`](reviews/DIFETTI_DI_ALTRI_CLIENT_2026-12.md), 24/12/2026; letti nel codice,
  non provati). Al punto 5 dell'ordine del lavoro, se una fase del piano per radici non li ha già chiusi: 2, 4, 6, 7, 8, 9, 10, 12, 13, 14, 15,
  il resto del 3 e del 5, e l'**11**, i segreti (il controllo prima dell'AI che con certe impostazioni non vede niente, e il
  token di un clone mostrato in *Messages*; S, proposto per la 0.35 e non scelto). Con loro tre cose piccole e frequenti: i
  pulsanti di *Reword Commit* fuori dallo schermo con un messaggio lungo, il *Pull* proposto dopo un primo push rifiutato che
  fallisce senza upstream, il segno verde della CI con più di cento verifiche e una fallita. **Fatto quando** passa la prova
  scritta in ogni caso.

- [ ] **La storia lunga: la ricerca, il salto a un commit lontano e il grafo con molte righe caricate** (decisa da Matteo il
  23/12/2026 come 0.36; dal 24/12 **il passo 1 è nella 0.36**, e **i passi 2–6 sono nella 0.37**, dopo la fase 11 del piano
  per radici: confermato da Matteo il 29/12/2026. Ai «Fatto quando» si aggiungono i nove punti di *Che cosa insegna alla 0.36* in
  [`reviews/DIFETTI_DI_ALTRI_CLIENT_2026-12.md`](reviews/DIFETTI_DI_ALTRI_CLIENT_2026-12.md); misure, rischi e
  prove in [`reviews/ANALISI_F1_F6.md`](reviews/ANALISI_F1_F6.md), sezioni 2.4, 3 e 8). Sei passi, in quest'ordine; ognuno sta in piedi da solo, e si tolgono dall'ultimo. Se il tempo non basta, si rimanda per primo
  il 6. I codici D1–D33 sono i difetti dell'[inventario](reviews/ANALISI_F1_F6_dati/inventario.md), parte (e). Le soglie le
  propone questa voce, con un margine sulle misure dell'analisi; il limite di 50 ms per fotogramma è quello dell'analisi.
  Prototipi e benchmark sono in `~/.cache/ctrlgit-review/storia-f1f6/`: restano finché il modello a indice non è fatto o scartato.

  **Che cosa si accetta che peggiori, e che cosa no** (Matteo, 29/12/2026; numeri del prototipo, a 300 000 commit caricati).
  Se il codice vero supera uno di questi limiti ci si ferma e si chiede a lui, non si sposta il limite.
  - *Mai*: un grafo sbagliato (passo 3), una ricerca che trova commit diversi da git o non li conta tutti, la selezione che
    salta dopo uno stage, F5 che non rilegge, un ordine diverso da quello di oggi (tranne le date prima del 1970, D26, e i commit
    dello stesso secondo con rami nascosti dove legge git: accettati da Matteo il 30/12/2026).
  - *Accettato, entro il limite*: la prima modifica di un file e l'elenco dei file appaiono dopo 1,2 s senza blocco (oggi 1,1
    a finestra bloccata), limite 1,4 s su Linux e 1,6 su Windows; il fotogramma di una pagina su Windows passa da 32 a 38 ms,
    43 con *Find* aperto, limite 50; con la sola prima pagina uno stage e un commit costano al più il 20 % in più; dopo un
    commit si aspettano ancora 1,5 s (oggi 3,1), limite 1,8 s su Linux e 2,1 su Windows.
  - *Accettato com'è*: le righe caricate restano finché la scheda è aperta, e tornando su una scheda scorsa in basso si
    rileggono (circa 3 s, come oggi); un autore molto frequente si cerca più lentamente di oggi, perché si contano tutti i
    trovati (stimato); i repository che legge git (*shallow*, grafts, replace, SHA-256, *reftable*) non guadagnano velocità
    nella ricerca; il kernel intero resta lento, 314 s per arrivare in fondo (misurato il 31/12/2026; circa 140 stimati con il passo 6): lo risolve il modello a indice, opzione 4 dell'analisi (*L'ordine del lavoro*, punto 3).

  1. ✅ **La ricerca corretta**: fatta il 28/12/2026 ([studio](reviews/STUDIO_RICERCA_0.36.md), con *com'è andata*). La regola è
     nelle schede `graph.find` e `graph.filter-search` e in un posto solo del nucleo (`commit_search.rs`), che il passo 2 riusa.
     Dei punti del passo 2 sono già fatti: la ricerca che si ferma a una lettera nuova, alla chiusura e al cambio di scheda; uno
     stage che non la fa ripartire a storia ferma; l'elenco non più filtrato tornando su una scheda lasciata mentre si chiudeva
     (punti 2 e 4 di *Che cosa insegna alla 0.36*, per l'imbuto). I quattro resti che erano qui sono chiusi nel passo 2.
  2. ✅ **La ricerca in tutta la storia e il grafo a partire da un commit**: fatta il 30/12/2026
     ([studio](reviews/STUDIO_STORIA_PASSO2_0.37.md), con *com'è andata* e le misure). L'imbuto cerca su thread suoi, fuori
     dall'aggiornamento: dà i trovati a mano a mano, li conta tutti, ne elenca 500 per volta, e quando la storia si muove guarda solo
     ciò che è cambiato. git resta per i casi speciali, con lo stesso confronto. Il commit-graph non si usa (decisione D36). *Show Graph
     From Here* e *Show in Graph* portano a qualunque commit; un salto che non arriva dice perché. Chiusi D1–D7, D12, D19, D22, D28, D29 e
     D30, i quattro resti del passo 1, due della fase 11 e la milestone [M7](spec/roadmap.md#m7--the-graph-reaches-every-commit).
     Restano, trovati lavorando:
     - ✅ con un filtro per cartella e *First-Parent* insieme, *Show in Graph* su un merge che il grafo ha non lo trovava (seme 1200148): corretto nella
       rilettura mirata della 0.37, 01/01/2027;
     - con un **filtro per percorso** l'imbuto si rifà intero quando la storia si muove (git semplifica i merge guardando tutta la storia):
       gira fuori dall'aggiornamento, quindi non si aspetta niente. **Fatto quando** si guardano solo i commit nuovi, con la prova a coppie, o
       è scritto qui che non serve. **S**;
     - con un **orologio sbagliato** nella storia, una mossa che cambia l'ordine di altri commit (un ramo tolto sotto quei commit) fa
       rifare la ricerca intera; dove legge git basta un commit così in tutta la storia. Il risultato è giusto, costa il tempo di una
       ricerca. **Fatto quando** una misura dice che pesa, o resta così. **S**;
     - testi che nessuno scrive a mano: un nome d'autore con il carattere `\x1f` o una riga d'autore senza data si leggono in modo
       diverso in process e con git, e un `git replace` fatto con il repository aperto in *reftable* si vede al primo *Refresh*.
       **Fatto quando** i due motori dicono lo stesso, o la guida lo dice. **S**;
     - su Linux il processo tiene per sé parte della memoria usata cercando (circa 100–170 MB in più a 300 000 commit), anche se l'app l'ha
       liberata. **Fatto quando** dopo la ricerca torna al sistema, o una misura su Windows dice che lì non succede e resta così. **S**;
     - il pannello dei dettagli **aperto su un commit** che viene sostituito nel terminale (`git replace`) tiene i genitori di prima finché non
       si sceglie di nuovo; la riga nel grafo è giusta. C'era già. **Fatto quando** il pannello rilegge, con un test. **S**;
     - `↑` dal primo trovato va all'ultimo **elencato**, non all'ultimo trovato. **Fatto quando** ci va, o lo dice. **S**;
     - ✅ un commit cercato dal suo **codice** è il primo trovato, subito e con lo stesso conteggio: con il passo 4 (31/12/2026), 8–9 ms sul
       kernel, dove arrivava dopo 9 s;
     - ✅ il menu di un commit trovato e non caricato non offre un *Fast-forward* che non farebbe niente: con il passo 4 (31/12/2026);
     - ✅ la **soglia del salto vicino** (fino a 50 000 righe) è rivista con le misure del passo 4 (31/12/2026) e **resta**: a 51 419 righe uno
       stage costa 0,03 s (era 0,4), un commit 0,15 s (era 0,4), caricarle tutte 0,4 s. Più in là ogni commit costerebbe di nuovo: 1,5 s a
       300 000 righe.
  3. ✅ **La prova sul grafo mostrato** (condizione obbligatoria, decisa da Matteo il 23/12/2026: i passi 4, 5 e 6 non si uniscono
     se trova anche un solo grafo sbagliato, su Linux o su Windows, e ognuno mostra che la prova si accorge del suo guasto tipico):
     fatta il 31/12/2026 ([studio](reviews/STUDIO_PROVA_GRAFO_0.37.md), con i numeri e che cosa non copre). È in
     `e2e_tests/graph_shown.rs`; il comando della prova intera è in [`DEVELOPMENT.md`](DEVELOPMENT.md), *The proof of the
     graph*. I difetti che ha trovato sono **corretti tutti** (scelta di Matteo, 30/12/2026), anche quelli che erano dei passi 4 e 6: D21,
     D26, il nome di un worktree che si muove, le pagine contate dalle righe, la pagina incrociata con un aggiornamento. La prova non ha
     più eccezioni per un difetto. Che cosa serve ai passi dopo:
     - **i guasti nuovi** vanno in `graph_faults.rs`, e il test `graph_lanes__the_proof_sees_every_fault` li prova. Il nucleo non si
       compila in modalità di test quando si prova l'interfaccia: un guasto nella lettura (le righe di git riusate) va messo dove
       l'interfaccia la riceve, come `spoil_the_rows`, o con un interruttore nascosto nel nucleo come `set_history_lookahead`;
     - la prova **conta le linee rifatte sul thread della finestra**, e dal passo 5 ne prende una sola per un grafo sbagliato: il secondo
       controllo del disegno, che nascondeva quasi tutte le linee vecchie, non nasconde più niente;
     - oltre alle 120 storie si lanciano **almeno 480 storie con semi mai usati**: i casi rari sono usciti solo da lì.
     Resta:
     - la prova non copre *reftable*, SHA-256 e grafts (`git replace` sì, dal passo 4). **Fatto quando** una parte delle storie li ha, o è scritto qui
       perché non serve. **S**;
     - la cartella di un altro worktree cancellata a mano si vede (`missing`) solo alla prima lettura intera o con F5, come prima. **Fatto
       quando** l'aggiornamento periodico la nota senza guardare la cartella sul thread di ogni giro: su un disco staccato quello
       sguardo può restare fermo. **S**.
  4. ✅ **L'aggiornamento che riusa le righe**: fatta il 31/12/2026 ([studio](reviews/STUDIO_RIUSO_RIGHE_0.37.md), con *com'è
     andata*, le misure e che cosa ha trovato il contro-revisore). Uno stage tiene righe e linee come sono; un commit, un fetch o un checkout
     leggono solo ciò che è arrivato; la vista resta sui commit che si guardano. A 300 360 righe, su Linux e su Windows: uno stage 3,1–3,3 → 0,05 s
     e 3,8–3,9 → 0,08; un commit 3,1–3,3 → 1,5–1,6 s e 3,7–3,9 → 1,7–1,8; memoria dopo un commit 509–559 → 259–310 MB e 502–599 → 256–305. Con la sola prima
     pagina niente è più lento. La prova del grafo: 0 grafi sbagliati su Linux (1 080 storie, 960 con semi nuovi) e su Windows (120 storie). I quattro guasti tipici del passo sono in
     `graph_faults.rs`, e la prova li vede.
     Resta:
     - sul **kernel intero** (1 510 634 commit caricati) un commit costa ancora 18 s, da 36: quasi tutto è disporre le linee, su un thread a
       parte. **Fatto quando** le linee si rifanno solo dove cambiano, o è scritto qui che arriva con l'ordine calcolato (opzione 4 dell'analisi,
       punto 3 dell'ordine del lavoro). **M**;
     - un commit **rovinato sul disco** dopo che le sue righe sono state lette si vede solo con *F5*: accettato nello studio, *F5* lo dice.
  5. ✅ **La finestra ferma alla prima modifica**: fatta il 01/01/2027 ([studio](reviews/STUDIO_PRIMA_MODIFICA_0.37.md), con *com'è andata*, le
     misure e che cosa ha trovato il contro-revisore). Ha retto l'alternativa: i file appaiono subito, il grafo resta com'è e le linee
     si rifanno su un thread. A 300 360 righe il fotogramma peggiore passa da 1 100–1 200 a 3–9 ms su Linux e da 1 170–1 290 a 2–5 ms su Windows; i
     file appaiono dopo 0,04 s (Linux) e 0,01 s (Windows), la riga delle modifiche dopo 1,1 e 1,2 s. Sul kernel intero: da 15,3 s di finestra
     ferma a 6–8 ms, la riga dopo 15 s. Le linee rifatte sul thread della finestra, nelle 120 storie di sempre, da 1 714 a **zero**: la prova
     ora prende per sbagliato un grafo che le rifà lì. Chiuso D18.
     Resta:
     - sul **kernel intero** la riga delle modifiche compare e sparisce dopo 15 s, e intanto un processore lavora: rifare solo le linee che cambiano
       non basta, perché un ramo indietro sposta i colori di tutte le righe. **Fatto quando** arriva il modello a indice (punto 3 dell'ordine
       del lavoro). **M**;
     - ✅ i due casi rari in cui la finestra rifaceva ancora le linee da sé, con una parte del repository illeggibile: corretti nella rilettura mirata della
       0.37, 01/01/2027. Resta solo un thread che fallisce.
  6. **Le pagine che crescono**: **tolto dalla 0.37** (31/12/2026). Il modello a indice, che ora viene subito dopo ciò che si può perdere, toglie
     le pagine: questo lavoro si butterebbe. Torna solo se la prova dice che un elenco solo non regge tutte le viste. Com'era (S). Una pagina raddoppia, da 500 a 16 000
     righe, solo mentre si scorre di continuo, e chi la legge sveglia la finestra. *Fine* premuto a 300 000 commit: 21,6 →
     3,6–3,9 s su Linux, 25,8–26,0 → 4,5 su Windows. Difetto: D23, le riletture intere per le date invertite: con pagine più
     grandi sono meno, a toglierle è l'ordine calcolato (opzione 4). **Rischi**: più righe caricate, e da lì ogni commit
     costa di più; 12 punti in silenzio; il fotogramma di una pagina su Windows passa da 32 a 38 ms, 43 con *Find* aperto;
     una pagina dura di più di oggi, e un clic nel mezzo aspetta. **Fatto quando**:
     - la prova intera non trova grafi sbagliati su Linux e su Windows, e fallisce se si aggiunge una pagina arrivata tardi;
     - *Fine* premuto a 300 359 commit arriva in fondo entro 5 s su Linux e 6 su Windows, e nessun fotogramma supera 50 ms sui
       due nodi, anche con *Find* aperto;
     - la rotella è provata nella finestra vera, 10 000 righe di seguito: la somma delle soste non è più lunga di oggi e
       nessuna supera 0,5 s;
     - con un test ciascuno (la pagina incrociata con un aggiornamento e il conto che parte dalle righe sono già fatti nel passo 3): un
       clic su un commit lontano con una pagina in arrivo non rilegge tutto; tornando su una scheda la pagina è di 500 righe; una
       rilettura lunga non azzera la crescita; entrando in un filtro per cartella il limite torna quello iniziale, e uscendo si
       ritrova quello di prima.

  **Non misurato** in tutti i passi: Windows con un antivirus acceso, macOS, Chromium. **Fatto quando** i passi 1–5 sono uniti
  con i loro «Fatto quando» (il 6 è rimandato, con il motivo). **L**.

- [ ] **Le firme del grafo lette con `git` sul runner Windows di GitHub** (21/12/2026, trovato correggendo il test
  instabile `e2e_a_repository_that_no_longer_exists_is_forgotten` per la 0.34.1): lì `inproc::signed_commits` ha
  rinunciato e `ops::signature_statuses` ha avviato `git log --no-walk --stdin --format=%H%x1f%G?` per commit non
  firmati (run `50594138667`); sul nodo Windows e su Linux si leggono in process. Se succede anche sui Windows degli
  utenti, è un processo git in più a ogni pagina del grafo. **Fatto quando** la causa è nota e corretta, o scritta qui
  con il perché non serve. **S–M**.

- [x] **Il test instabile `an_editor_opens_a_file_from_its_folder`** — fatto il 23/12/2026 (fallito una volta su due
  suite complete su Linux durante il passaggio a `merman` 0.13.1, che non lo tocca). Aspettava che il file `ran` esistesse,
  ma la shell lo crea vuoto un istante prima di scriverci. Ora lo script scrive altrove e rinomina; lo stesso difetto era
  in `an_editor_with_spaces_in_its_path_and_arguments_starts`, l'altro test di `platform_tests.rs` che aspetta un file.

- [x] **Rendere pubblico il repository** — fatto il 16/12/2026 (Matteo, 16/12/2026: dopo la 0.33.0, nella stessa fase dei documenti per
  l'utente allineati al codice, che è fatta: regola R2.9, `docs/spec/user_docs.py` in `check.sh`, `CHANGELOG.md`).
  Oggi è privato. Nella storia non ci sono segreti veri (16/12/2026: token GitHub, GitLab, OpenAI, AWS e chiavi private
  cercati in tutti i 1034 commit; solo segnaposto dei test e dei documenti), c'è la licenza MIT, e l'albero non nomina
  altri client. **Deciso e fatto nella fase del 16/12/2026**:
  - **La storia si pubblica così com'è** (scelta di Matteo, 16/12/2026), con i nomi degli altri client nei messaggi e
    nelle vecchie versioni dei documenti (Client A in 97 commit). Niente riscrittura né repository nuovo: SHA, tag,
    release, link e flusso di `win.sh` restano come sono.
  - **I documenti di lavoro in italiano** (`docs/reviews`, `docs/ROADMAP.md`) restano pubblici; il README di
    `docs/reviews` dice che sono documenti di lavoro, non documentazione per l'utente.
  - **I nomi dei nodi** in `AGENTS.md`, nelle skill e in `win.sh` restano (nessun indirizzo, e sono già nella storia).
  - **Le email dei commit**: quella di Matteo resta la gmail anche per i commit futuri (niente noreply).
  - **`SECURITY.md`** scritto: segnalazione privata delle vulnerabilità di GitHub, solo l'ultima versione riceve
    correzioni; il README lo cita nella sezione *Security*.

  **Fatto il 16/12/2026**: i due altri contributori hanno detto sì (le loro email restano nella storia); su richiesta di
  Matteo, la regia ha cambiato la descrizione del repository (*A desktop Git client written in Rust: a native window
  drawn with wgpu, no Electron or web view*, senza la virgola fuori posto e il *fast* non misurato), lo ha reso pubblico
  e ha acceso la segnalazione privata delle vulnerabilità (`gh api …/private-vulnerability-reporting`: `enabled`).
  Prima, nello stesso giorno: la parte alta del README con logo, GIF, screenshot e il link PayPal, e
  `.github/FUNDING.yml` (commit `c95332e4`).
  - Da pubblico: le Actions sui runner standard sono gratuite (CI e release di nuovo su Actions, vedi la skill
    `release`) e la firma del codice gratuita per i progetti open source (SignPath) chiude la voce *Firma del codice*:
    la firma resta in quella voce, il ritorno su Actions nella voce *CI e release di nuovo su GitHub Actions*
    (sezione 4).

  **Fatto quando** il repository è pubblico e la segnalazione privata è accesa. **S**.

- [ ] **Lettura dello stato su Windows: manca la misura del PC di lavoro** (resto della voce
  "Lettura in-process dello stato due volte più lenta di `git status` su Windows",
  `REVISIONE_VISTA_GIT_2026-11-20.md` 6.3 punto 4, review 2026-11-25 D14). **Sistemata sui nodi
  nella fase 1 della 0.32** ([`reviews/MISURA_FASE1_0.32.md`](reviews/MISURA_FASE1_0.32.md)): la
  causa era la ricerca dei file non tracciati di gitoxide, su un thread solo (su Windows leggere le
  cartelle costa 122 ms su un thread e 23 su dodici, per 100 000 file); ora gira su un thread per
  processore (`git::untracked_walk`). Nodo Windows, Defender spento, 100 001 file, cinque report:
  da 1,64–1,71 × a **1,04–1,16 ×** `git status` (157–175 contro 149–152 ms), sotto la soglia di
  1,2 × del criterio 3, ma con poco margine; nodo Linux da 1,03–1,12 × a 0,88–0,91 ×. **Manca** il
  *Performance Report* del PC di lavoro, con l'antivirus aziendale: il "prima" (v0.31.0) e il
  "dopo" (il pacchetto di prova della fase, `dist\dry-run\` del nodo Windows, o la prossima
  versione). **Fatto quando** il report "dopo" del PC di lavoro dà la rilettura dello stato entro
  1,2 × `git status`; se non passa, si guarda il costo per cartella delle ricerche che partono da
  una sottocartella (una dozzina di accessi al disco ciascuna, che l'antivirus rallenta; al più
  256, solo per cartelle di 64 file tracciati o più). Ferma la 1.0 (criterio 3).

- [x] **Un repository con centinaia di sottomoduli si apre lento** — fatto il 19/12/2026 (fase 7 del piano 0.34;
  trovato dalle prove Windows della fase 8 della 0.33, [sezione 8](reviews/PROVE_WINDOWS_0.33.md)): con 600 sottomoduli
  il grafo è a schermo in 1,8–1,9 s sul nodo Windows con 4 processi git (erano 28,5–28,9 s e 1 804), compreso il
  controllo di fiducia, che legge insieme le impostazioni di tutti i sottomoduli; avanti e indietro si contano in
  process. Senza `ignore = all`, quando si legge anche il lavoro dentro ogni sottomodulo, 2,5–2,6 s (3,2 la prima volta).

### Le milestone della specifica

Le lacune della specifica in [`docs/spec/`](spec/README.md) (le schede che differiscono dal codice, le
regole *Target*, i rischi) sono nelle milestone di [`docs/spec/roadmap.md`](spec/roadmap.md): qui una
voce per milestone, per deciderle come le altre (decisione di Matteo del 12/12/2026). Un difetto che ha
una scheda vive solo nella sua riga **Differs**, non qui; un difetto senza scheda è una voce di questa
roadmap, e [`risks.md`](spec/risks.md) rimanda a lei. Le schede sono controllate contro il codice nella
fase 6 della 0.32 ([`reviews/PASSATA_SPECIFICA_0.32.md`](reviews/PASSATA_SPECIFICA_0.32.md)). M0, il
controllo dei documenti a ogni cambiamento, è chiusa con la fase 6 della 0.32.

- [x] **M1 — Niente si perde senza chiedere** ([M1](spec/roadmap.md#m1--nothing-lost-without-asking)):
  11 schede, i rischi RS1, RS2 e RS9. **Chiusa** con le fasi 1 (16/12/2026: `undo.undo`, `settings.theme`,
  `app.show-working-changes`, RS1 tolto) e 2 (17/12/2026) del piano 0.34: lo stash applicato in conflitto dice che
  lo stash resta e niente da continuare, la ricerca dei commit persi annullata non dice più *No lost commits* e si
  ferma col cambio di repository, il cherry-pick fermo si chiama cherry-pick (D27, era la voce *Il cherry-pick fermo su
  un conflitto si chiama Rebase Conflicts*), *Use separate Push URL* tolto toglie i `pushurl` (e *Git: Edit Remote
  URL…* nella palette), l'archivio con destinazione relativa va nel repository, `tag.delete-remote` ha il suo test;
  RS9 tolto, RS2 resta solo per `settings.import` e passa a M2.
- [x] **M2 — Impostazioni che non si perdono mai**
  ([M2](spec/roadmap.md#m2--settings-that-are-never-lost)): 3 schede, i rischi RS2 (`settings.import`, da M1), RS3
  e RS13. **Chiusa** con le fasi 3 e 3b del piano 0.34 (18/12/2026). Fase 3: `settings.read` e `settings.save`
  *Documented*, `config.json` illeggibile mai scritto (D29, *Retry*), più istanze con lock e merge a tre (D28), backup
  datati, il cursore salvato al rilascio. Fase 3b: `settings.import` chiede, fa una copia datata e tiene ciò che è di
  questa macchina (*Preferences: Import Settings…* nella palette); `ctrlgit.ai` letto campo per campo;
  `commit-messages.json` con versione 2, copie datate, taglio invece della sostituzione e merge fra istanze (D30, era
  Q6); la lista del portachiavi riletta prima di scriverla; i test di `ctrlgit-core` senza la configurazione git di
  chi li lancia; `CTRLGIT_CONFIG_DIR` con un servizio del portachiavi suo. RS2, RS3 e RS13 tolti.
- [x] **M3 — La finestra non aspetta mai** ([M3](spec/roadmap.md#m3--the-window-never-waits)): 14
  schede, i rischi RS4, RS5 e RS14 (i budget). **Chiusa** con le fasi 6a (18/12/2026), 6b e 6c (19/12/2026) del piano
  0.34. 6a: il conteggio per thread (`git::exec::take_window_thread_work`), `commit.gpgSign` all'apertura, `rev-list
  --count`, le tre schede di Settings, la CLI dell'AI per *AI Generate*; la storia del kernel fino in fondo. 6b:
  *Save*, *Mark resolved* e lo strumento esterno nella coda del repository, l'apertura dei conflitti e lo stato di
  rerere letti su un thread, il push che controlla ogni gitlink cambiato. 6c: la vista di un file e il blame letti su un
  thread, il blame che disegna solo le righe a schermo e segue il file, gli attributi di LFS dei menu, le ricerche dei
  programmi dell'AI e del `git` di sistema, i budget QA15–QA19 con i loro test. RS4 e RS5 tolti, RS14 senza i budget.
  Quello che non era in una scheda di M3 ed è rimasto: le tre voci qui sotto.
- [ ] **Il controllo dei sottomoduli prima di un push: memoria, cloni *Treeless*, percorsi non UTF-8** (trovati dalla
  contro-revisione della fase 6b del piano 0.34, 19/12/2026): la memoria, che sul kernel arriva a 620 MB di picco con
  9 166 commit da spingere (1,2 s, sul thread del push; un limite più basso di 20 000, o gli alberi letti un commit alla
  volta); un clone *Treeless* **con** sottomoduli, spinto a un remote mai scaricato, dove `git log` scarica gli alberi
  un commit alla volta (300 commit, 302 `git fetch`; senza sottomoduli il controllo non parte più); un gitlink a un
  percorso non UTF-8 o con `:`, che git controlla e CtrlGit salta (detto nella scheda). **Fatto quando** ciascuno è
  corretto, con il numero prima e dopo per i primi due, o lasciato per scelta qui. **S–M.**
- [ ] **Letture piccole rimaste sul thread della finestra, fuori dalle schede di M3** (lasciate dalla fase 6c del piano
  0.34, 19/12/2026): l'editor di un file che si apre e si salva (al più 1 MB, `diff.edit-file`: `CodeEditor::open` e
  *Save*, un file per clic); la sonda del percorso scritto a mano per il `git` in *Settings → General* (un `is_file`);
  la sonda di un link dell'anteprima Markdown al clic (`diff.markdown-link`); le sonde della fiducia all'apertura di un
  repository (`trust_key`, `check_key`: sezione 3). Nessuna avvia git. **Fatto quando** sono su un thread come le altre
  (`read_then`), con un test che conta zero letture, o restano per scelta con il numero misurato su Windows. **S.**
  Della stessa fase, due punti della contro-revisione lasciati (bassi, non visti sulle due macchine): le voci di LFS
  di un menu arrivano appena si sanno, e se la lettura dura più di un frame spostano in giù *Copy Relative Path* e *Copy
  Full Path* (si toglie mettendole in fondo al menu); le ricerche dei programmi (strumenti, AI, `git`) sono in fila su
  un thread solo (`tool_probe.rs`), quindi un `git config` bloccato su una condivisione morta le tiene su *Looking
  for…*.
- [ ] ***Unstage* di un file lento su Windows con 100 000 file** (visto misurando i budget nella fase 6c del piano 0.34,
  19/12/2026, `bench_budgets`): il file passa tra i *Staged* e gli *Unstaged* dopo 2,2 s, contro 0,3 s dello *Stage*
  (Linux: 0,18 e 0,17 s). La finestra non si ferma (18–32 ms). Il comando è `git reset HEAD -- <file>`; l'ipotesi, da
  verificare, è che alla fine rinfreschi tutto l'indice (`--no-refresh`, da git 2.36, o `git restore --staged` lo
  eviterebbero). **Fatto quando** la causa è misurata e l'*Unstage* costa quanto lo *Stage*, o resta per scelta con il
  perché. **S.**
- [ ] **M4 — Ogni azione nella palette** ([M4](spec/roadmap.md#m4--every-action-in-the-palette)): 20
  schede, il rischio RS6. I comandi che mancano (reword, commit senza hook, rinomina e rimozione dei
  remoti, tag, stash, patch, worktree, sottomoduli, *Cancel*, solo, cronologia dei file, modi del diff,
  AI sui conflitti, credenziali salvate). **M.**
- [ ] **M5 — La palette dice perché, ed esegue il codice del pulsante**
  ([M5](spec/roadmap.md#m5--the-palette-says-why-and-runs-the-buttons-code)): 19 schede, i rischi RS7, RS8
  e RS10. Comandi offerti quando non possono girare, interruttori senza On/Off, comandi che non fanno
  ciò che fa il pulsante, `gh`/`glab`/`az` fuori dalla *Git Console*. Dopo M4. **M.**
- [x] **M6 — La guida dice il vero** ([M6](spec/roadmap.md#m6--the-guide-tells-the-truth)): 8 schede, il
  rischio RS11. Per ognuna si sceglie se cambiare il codice o la guida; ci sono anche i testi che dicono
  `"Working Copy"` invece di *working tree* (D26). **M.** Fatta il 18/12/2026 (fase 5 del piano 0.34; le tre schede
  delle patch già prima, D26): `Esc` in modifica da Compare, `Ctrl+S` nel merge tool, la storia delle righe nella
  vista del file di un commit, la lista *Files* riletta quando cambia l'indice; per i fine riga cambia il testo di
  Settings (l'editor tiene quelli del file). RS11 tolto.
- [x] **M7 — Il grafo arriva a ogni commit** ([M7](spec/roadmap.md#m7--the-graph-reaches-every-commit)): 2 schede,
  `graph.load-more` (D1) e `history.search-code` (D12). Fatta il 30/12/2026 con il passo 2 della storia lunga.
- [ ] **Il confronto di tutte le 330 schede con il codice** (dalla fase 6 della 0.32, decisione di Matteo
  del 13/12/2026: dopo, quando lo decide). La fase 6 ha controllato le 86 schede *Differs*, le regole
  *Target* e i rischi, non le altre 244 schede riga per riga (funzione, punti d'ingresso, comandi git,
  pericolo, undo, test, accettazione), né le funzionalità senza scheda (voci di menu, operazioni di
  `ctrlgit-core::ops` chiamate dall'interfaccia). **Fatto quando** un documento in `docs/reviews/` dice per
  ogni area che cosa è stato confrontato, che cosa è cambiato e che cosa resta, con il verdetto sulla
  completezza secondo la skill `project-spec`, ogni funzionalità ha la sua scheda e `check.sh` dice *no
  problems*; con una contro-revisione. Lettori in parallelo per area (skill `project-spec`). **L.**

### Media priorità

- [ ] **Difetti del codice trovati dalla passata sui documenti** (16/12/2026, fase dei documenti allineati: ogni
  frase dei documenti per l'utente confrontata con il codice). Quelli che hanno una riga **Differs** nella loro scheda
  non sono qui. Corretti, ognuno con il suo test: `AiConfig` letto a metà (fase 3b del piano 0.34); il crash log, le
  worktree senza `-z`, i thread senza `run_caught`, le immagini non lette (D-A) e il reword a un'operazione ferma (D-B)
  (fase 4); i testi dell'interfaccia sbagliati, i colori di pericolo mancanti e i colori scritti a mano (fase 8,
  19/12/2026: R10.6 ora è tenuta da `rule_r10_6__colors_are_the_theme_s`). Restano:
  - **da provare su un Mac**: `⌘H` (il Reflog) è con ogni probabilità preso da macOS per *Nascondi* (`keys.rs:199`); la
    guida non lo promette più. Con la voce C6 (macOS non prima della 1.0, D19);
  - il reword di un commit più vecchio converte (Latin-1, `verify_utf8`) anche l'intestazione `mergetag` che tiene, e
    un tag firmato con byte non UTF-8 non verifica più: git fa lo stesso quando scrive un commit (`verify_utf8` su
    tutto l'oggetto), ma `git rebase` la toglie. Da decidere se tenerla intatta (S);
  - ogni panic preso (`run_caught`) ora risolve un backtrace intero e riscrive `ctrlgit_crash.log`: su un thread di
    lavoro, solo a un panic; da misurare su Windows con i PDB se un panic ripetuto si sente (S);
  - a uno stop `edit` con modifiche in stage il reword lascia fuori lo stage (`--amend --only`, come git) e
    *Continue* si ferma poi su *You have uncommitted changes*: il dialogo potrebbe dirlo (S).

  **Fatto quando** ognuno è corretto con il suo test, o Matteo ha deciso di lasciarlo. **S.**

- [ ] **Correzioni della revisione mirata della 0.34** ([`reviews/REVISIONE_MIRATA_0.34.md`](reviews/REVISIONE_MIRATA_0.34.md),
  20/12/2026). Nel documento ogni punto ha file, riga e correzione proposta.
  - [x] **Scelti da Matteo per la fase 9b** (20/12/2026, tutta la proposta) — fatto il 21/12/2026: B1, B2, I1–I4, I8,
    I10–I12, I9 per link e sottomoduli, I5 per *Branch from Stash*, I6 e I7 per il fetch automatico, i minori 8, 9, 13,
    14, 21–24, 33, 35, 36 e 37, ognuno con un test che fallisce senza la correzione; B1 e B2 riprovati nella finestra
    vera su Windows (`reviews/REVISIONE_MIRATA_0.34_schermate/9b-*`). La CI si vede dopo il push.
  - **Note minori delle due contro-revisioni della 9b** (21/12/2026), lasciate qui:
    - I8: il modello di una 0.32 quando il fornitore cambia prima del primo salvataggio; da provare, confidenza bassa.
    - ✅ B1: *Show Commit* del range-diff e *Finish* del bisect con il commit mostrato: le scelte non salvate restavano già dal
      24/12/2026 (`4ee6867f`), ma la finestra di *Range-Diff* si chiudeva; ora resta, e un test copre le due strade, il salto al
      grafo e l'imbuto acceso sotto il merge tool (30/12/2026).
    - B1: il Markdown aperto dalla scheda Files, rifiutato per le scelte non salvate, segna comunque l'anteprima come
      scelta e lascia una voce di *indietro* (`markdown_view.rs`, `open_file_at`); nessun dato perso.
    - I4: Space non mette in stage con un editor sullo schermo anche quando l'editor non ha modifiche, e non lo dice.
    - Minore 13: dopo *Leave anyway* parte un secondo controllo di fiducia per un repository già controllato (un thread
      in più, fino a circa 440 ms con molti sottomoduli).
    - I9: il percorso dei link su Windows non ha un test (i link lì chiedono privilegi); in un repository SHA-256 un link
      con una destinazione non UTF-8 fa rifiutare l'Undo, per prudenza.
    - Minore 24: *Trust* e *Don't Open* della domanda di fiducia all'avvio dicono gli avvisi, ma senza un test.
    - B2: un file con marcatori della sua `conflict-marker-size` si apre come conflitto unico con A scelto, non hunk per
      hunk (c'era già).
    - I1: *Overwrite* con il Cestino acceso passa dal cestino della guardia (`move_to_bin`), le cui frasi sono scritte per
      gli scarti (al plurale, "git did not run"); con un `index.lock` rimasto dice che CtrlGit offre di toglierlo, ma
      l'offerta non arriva (`is_lock_file_error` non riconosce il testo della guardia; forse anche negli scarti).
    - I1: la risposta a **File Changed on Disk** non è legata all'editor la cui Save fu rifiutata: un conflitto riaperto
      sullo stesso percorso nel frattempo prenderebbe *Overwrite* senza il controllo; e durante il salvataggio di una
      versione *Overwrite* dice di aspettare e va ridato.
    - I1: *Reload from Disk* non fa nulla, senza dirlo, se una lettura di conflitto è già in corso (`reopen_conflict`,
      c'era già); con il merge tool su un altro file la barra dice *nothing was written* anche per *Reload*, dove
      *nothing was done* direbbe meglio. Senza test: *Reload* risposto da un'altra scheda e il ramo *no longer shows it*.
    **Fatto quando** ognuna ha un test o la scheda dice il limite. **S** ciascuna.
  - [x] **I5, il resto** — fatto il 24/12/2026 (*La 0.35*, punto 5b): *Check Out Pull Request* con la CLI del servizio e
    ogni aggiornamento dei sottomoduli rifiutano come un checkout; e con loro merge, rebase e le altre (voce *Merge, pull,
    rebase, cherry-pick e bisect sopra un gitlink*).
  - [x] **I6 e I7, il resto** — fatto il 23/12/2026 (*La 0.35*, punto 5), con la voce *Un repository annidato che diventa
    sottomodulo*. I casi del rapporto di V sono chiusi anche senza la riga sul fetch automatico.
  - **I9, il resto**: l'Undo di un reset misto in uno sparse checkout, se il commit tocca file dentro e fuori dal cono.
    **Fatto quando** Undo rimette ramo e indice, con un test, e un reset `--hard` non è mai preso per un misto. **M**.
  - **Minore 23, il resto**: dopo *Retry* le schede salvate tornano nella finestra passando dalla domanda di fiducia.
    **Fatto quando** un test apre con il file illeggibile, fa *Retry* e ritrova le schede, anche nel file. **M**.
  - **Conflitti e rebase**: i minori 1 (strumento esterno dopo *Skip*), 2 (rename/rename senza un'uscita visibile), 3 (un
    `exec` fallito detto conflitto), 4 (*Merge failed* con rerere), 5 (il lato B *from main*), 6 (*Continue without hooks*
    senza hook) e 7 (selezione dopo un giro in un altro repository, **M**). **Fatto quando** ognuno ha un test sul testo o
    sullo stato giusto. **S** gli altri.
  - **Viste e grafo**: i minori 10 (immagine ed esadecimale non seguono il disco, **S–M**), 11, 12, 15 (numeri di riga da
    100.000 in su), 16 (*Discard Hunk* e *Stage Hunk* più larghi del pulsante), 17 (*Combine Commits* fuori dalla
    finestra), 18 (*Delete All N…* con `-D` non dice che cosa si perde, **S–M**), 19 (un sottomodulo diventato file in due
    righe) e 20 (sottomoduli tutti *modules/t…*). **Fatto quando** ognuno ha un test, e 15, 16, 17 e 20 uno scatto nella
    finestra vera. **S** gli altri.
  - **Impostazioni e cronologia**: i minori 25 (`config.json.tmp` su disco pieno), 26 (recenti e categorie fra due
    finestre, **S–M**), 27 (messaggio riscritto dopo *Clear History*), 28 (BOM), 29 (file di sola lettura o collegato su
    Linux) e 30 (l'import che cambia indirizzo dell'AI ed eseguibile di git senza dirlo, **S–M**, domanda D4). **Fatto
    quando** ognuno ha un test, o la scheda dice il limite. **S** gli altri.
  - **Git, test e documenti**: i minori 31 (*Push Tag* e i sottomoduli, testo **S**, controllo **M**), 32 (la precedenza
    di `.git/info/attributes` per LFS, **S–M**), 34 (un test che fallisce con git 2.39.5, **S**) e 38 (specifica e
    architettura rimaste indietro, con 31 riferimenti `file:riga` scaduti, **S**). **Fatto quando** il 31 rifiuta o la
    guida lo dice, il 32 dà la risposta di `git check-attr`, il 34 passa con git 2.39.5 e i testi del 38 sono corretti.

- [x] **Correzioni della revisione mirata della 0.33** — fatto il 19/12/2026 (fase 8 del piano 0.34;
  [`reviews/REVISIONE_MIRATA_0.33.md`](reviews/REVISIONE_MIRATA_0.33.md), con il file, la riga e la riproduzione di
  ogni punto). Le fasi 10b e 10c della 0.33 e la fase 1 del piano 0.34 avevano corretto I1–I4 e i minori 1–3, 5, 7, 11,
  14–20, 22, 24, 25, 27 e 28; la fase 8 i minori 4, 6, 8, 9, 10, 12, 13, 23 e 26, i quattro punti *Fuori dal diff*, i
  cinque *Lasciati dalla 10b* e i residui della 10c, ognuno con il suo test. Il **21** (un'azione con due nomi,
  "checkout" come verbo) è della voce dei nomi (B1/B2). Non era un difetto il residuo della 10c sul Cestino cambiato a
  domanda aperta: le Impostazioni non si aprono sopra un dialogo (`something_on_top`).
- [ ] **Il punto di uno stash trascinato su un commit apre *Combine Commits*** (fase 8 del piano 0.34, 19/12/2026,
  trovato leggendo): nel grafo il punto di ogni riga si trascina su un'altra per unire due commit, anche quello di uno
  stash (`graph/canvas.rs`, `dot_dnd`), che non è un commit della storia. **Da fare**: provare che cosa risponde il
  dialogo, e non offrire il trascinamento per uno stash, né come sorgente né come arrivo. **Fatto quando** un test
  trascina il punto di uno stash e non si apre niente. **S.**

- [x] **Un repository annidato che diventa sottomodulo su un altro ramo non passa dal controllo di fiducia** — fatto il
  23/12/2026 (*La 0.35*, punto 5): si conosce dall'apertura, e CtrlGit chiede prima che git ci entri.
- [ ] **I test di I6 e I7 da rimettere dopo la 0.35** (Matteo, 23/12/2026): i test che provano il controllo di fiducia sui
  sottomoduli e sui repository annidati restano fuori dal repository pubblico finché la versione installata ha ancora i
  difetti; qui ci sono quelli sui sottomoduli normali (`ordinary_submodules.rs`) e il confronto con `git pull`. Sono sul
  nodo Linux in `~/.cache/ctrlgit-review/i6i7`, con un `LEGGIMI.md` che dice dove vanno; hanno girato su Linux e Windows,
  non su macOS. **Fatto quando**, uscita la 0.35, sono nel repository, le schede li nominano e la CI li passa sui tre
  sistemi. **S.**
- [ ] **La storia intera letta a pezzi nel controllo degli annidati** (23/12/2026, contro-revisione del passo 5 della
  0.35): quando la ricerca non può restringere la storia a una cartella, il primo comando che può entrare in un
  sottomodulo legge tutto il `git log --raw` e lo tiene in memoria (sul kernel 81 s e 457 MB, una volta per apertura).
  Succede solo in casi rari, mai in un repository che la ricerca legge per intero. **Da fare**: leggerlo mentre arriva e
  tenere solo i sottomoduli. **Fatto quando** la memoria non cresce con la storia, con la misura prima e dopo. **S.**
- [ ] **I commit dei sottomoduli dopo un fetch automatico** (23/12/2026, visto nel passo 5 della 0.35; c'era già dalla
  0.34): il fetch automatico aggiorna i rami remoti del repository e non entra nei sottomoduli, quindi il *Fetch* premuto
  dopo non vede niente di nuovo e non porta i loro commit; arrivano con *Update Submodule*, o con il prossimo commit che
  li sposta. È ciò che fa git dopo un `git fetch --no-recurse-submodules`. **Da fare**: ricordare i riferimenti di prima
  del fetch automatico e darli al *Fetch* dell'utente come punto di partenza. **Fatto quando** un test fa il fetch
  automatico, poi *Fetch*, e il sottomodulo ha il commit nuovo. **S.**
- [ ] **I pattern di Git LFS dati da una macro** (fase 8 del piano 0.34, 19/12/2026, contro-revisione): con
  `[attr]grande filter=lfs` e `*.psd grande` nel `.gitattributes`, git manda i file a LFS e CtrlGit dice che il
  repository non usa Git LFS (`lfs_patterns` guarda solo `filter=lfs` sulla riga). `git lfs track` non scrive mai una
  macro: sono file fatti a mano. **Da fare**: leggere le macro del `.gitattributes` della radice e di
  `.git/info/attributes`, le sole che git accetta. **Fatto quando** un repository così è detto con Git LFS, con test. **S.**

- [x] **`rewrite::fd_drop_a_shift_click_range_with_delete` instabile su Windows sotto carico** — fatto il 19/12/2026
  (fase 8 del piano 0.34). Era un difetto dell'app, quello supposto: un refresh caduto a metà del `git rebase -i` del
  drop diventava il "prima" di quello dopo, e la selezione finiva una riga più giù. Ora la selezione si segue dallo
  stato di prima dell'operazione (`refresh::FollowFrom`), con un test che fa cadere un refresh a metà del rebase e
  fallisce senza la correzione. Cinque suite intere sul nodo Windows (19 e 20/12/2026, le ultime tre sul codice
  definitivo) senza questo fallimento.

- [ ] **Durante un refresh di 100 000 file la finestra si ferma un po' di più su Windows**
  (fase 1 della 0.32): la ricerca dei non tracciati occupa tutti i processori insieme al confronto
  dei file tracciati di gitoxide, e nel *Performance Report* "the refresh after them" va da
  4,9–9,8 ms a 5,9–14 ms (fino a 28 ms in una prima versione; soglia 100 ms). Con i thread della ricerca a priorità *below normal* la
  finestra torna a 7–12 ms, ma la rilettura sale a 1,10–1,23 × `git status` (un report oltre la
  soglia); con metà dei thread 1,12 ×. La priorità normale dei thread è confermata da Matteo il
  12/12/2026. **Misurato nella fase 5 della 0.33** ([`reviews/MISURA_FASE5_0.33.md`](reviews/MISURA_FASE5_0.33.md),
  sezione 2, cinque report per variante): oggi 5,7–26 ms, rilettura 1,06–1,14 ×; con il confronto di gix su
  metà dei processori (`thread_limit`) 7,4–31 ms e 0,91–1,03 ×; con il thread della finestra *above normal*
  5,0–18 ms e 1,04–1,17 ×; con le due insieme 4,5–25 ms (quattro report su cinque entro 6,9 ms) e 0,92–0,99 ×.
  Matteo ha scelto di lasciare com'è (14/12/2026). **Fatto quando** la finestra non si ferma più di prima
  senza che la rilettura superi 1,2 ×; le due strade misurate sono la base per riprenderla, o leggere ogni
  cartella una volta sola per i due.

- [ ] **La documentazione per la 1.0** (chiesta da Matteo il 07/12/2026;
  [`reviews/PROPOSTA_CRITERI_1_0.md`](reviews/PROPOSTA_CRITERI_1_0.md), criterio 10). La guida per
  l'utente è cresciuta per aggiunte (225 paragrafi oltre i 400 caratteri, il più lungo di 6 700), il
  README mescola presentazione e configurazione, ARCHITECTURE e DEVELOPMENT vanno controllati dopo la
  ristrutturazione, e `docs/reviews/` è pubblico. **Fatto quando** è vero il "Fatto quando" del
  criterio 10. Si fa durante il periodo d'uso senza funzionalità nuove (criterio 7).

- [ ] **Su un albero "toccato" ogni rilettura dello stato rilegge il contenuto dei file, finché
  qualcuno non riscrive l'indice** (trovato nella fase 3 della 0.31,
  [`reviews/MISURA_BASE_0.31.md`](reviews/MISURA_BASE_0.31.md) sezione 3). Quando i file hanno la
  data cambiata e il contenuto uguale (un programma che li riscrive uguali, una copia della
  cartella, una sincronizzazione), i dati di `stat` dell'indice non corrispondono più e il lettore
  in processo deve rileggere ogni file per sapere che non è cambiato; non scrive mai l'indice,
  quindi lo rifà a ogni refresh. Sul nodo Windows,
  100 001 file toccati: **1,1–1,2 s per rilettura, sempre**, contro 212 ms con l'indice fresco;
  sul nodo Linux 183–188 ms contro 62 ms. Un `git status` normale (6,1 s la prima volta su
  Windows) o *Refresh Git's View* riscrivono l'indice e si torna a 212 ms; anche i `git diff` dei
  guard lo rinfrescano, quando l'utente fa un'azione che li usa. Il rapporto del *Performance
  Report* non lo vede (il suo `git status` non riscrive l'indice ed è lento anche lui sullo stesso
  albero): il problema è il costo assoluto, 1,1–1,2 s a ogni refresh senza fine, mentre un `git
  status` da terminale paga una volta (6,1 s) e poi torna a circa 155 ms. **Fatto quando** il lettore in processo, se trova file
  con la data cambiata e il contenuto uguale, fa rinfrescare l'indice una volta sul worker (per
  esempio `git update-index -q --refresh` o lo `status` di *Refresh Git's View*, solo se
  `index.lock` è libero e nessuna azione di CtrlGit è in corso, come fa `git status` con i lock
  opzionali), e `bench_status` su un albero toccato torna al numero dell'indice fresco dalla seconda
  lettura, sul nodo Windows; il comportamento rispetta la skill `git-semantics` (un `git status`
  da terminale fa lo stesso). **S–M.**

- [ ] **Revisione dell'interfaccia: menu, palette e impostazioni con gli occhi di un utente nuovo**
  (chiesta da Matteo l'08/12/2026, "fondamentale nessuna dead road e correttezza del tutto"). Finora le
  revisioni hanno guardato se CtrlGit fa ciò che fa git, non se l'interfaccia ha senso per chi la apre la
  prima volta, e ci sono errori grossolani che un utente nota subito. Esempi trovati dalla regia:
  - con la barra stretta *View* (e *Help*) finiscono dentro *File*;
  - righe con un testo intero e poi i pulsanti a destra, che con un testo lungo li coprono (trovate
    nella fase 4 della 0.31, che ha corretto la finestra delle PR, *Locally Ignored Files* e *Recent
    Repositories*): la barra dei rami nascosti in cima al grafo (`app.rs`, "Elements hidden in
    graph: …" con `"Show All (Unmute All)"`) e il piede della palette (`command_palette.rs`, il motivo
    di un comando spento con il conto a destra), entrambe con testi limitati;
  - dalla revisione mirata della 0.31 ([`reviews/REVISIONE_RELEASE_0.31.0.md`](reviews/REVISIONE_RELEASE_0.31.0.md)), tutti **S**: minore 14, dopo un cherry-pick di 250
    commit il pannello resta su "250 Commits Selected" di prima, con l'intestazione tagliata ("250
    Commits Selec…") e nessun messaggio di fine, e `rev-list --no-walk=unsorted --min-parents=2
    --stdin` gira due volte per azione (**Fatto quando** dopo il cherry-pick la selezione passa ai
    commit nuovi, o si svuota, con un messaggio di fine, e la lettura dei merge gira una volta);
    il minore 18 (i menu larghi quanto la finestra) l'ha fatto la fase 1 della 0.33.

  (I due errori di *File* trovati dalla regia, *New Repository Tab…* doppione di *Open Repository…* e
  *Check for Updates* fuori da *Help*, li ha corretti la fase 2b della 0.31.)

  **Che cosa guarda**, nella finestra vera:
  - la barra dei menu, i menu contestuali (commit, file, rami, sidebar, schede), la palette e le
    scorciatoie;
  - le **Impostazioni**: le sezioni (`crates/ctrlgit-ui/src/settings/`, 14 pagine) e il posto di ogni
    opzione.

  **Che cosa cerca:**
  - doppioni: voci diverse che fanno la stessa cosa, o una cosa con due nomi;
  - voci nel menu o nella sezione sbagliata, sezioni da unire o da dividere;
  - nomi diversi fra menu, palette, guida e impostazioni;
  - scorciatoie doppie o in conflitto;
  - **strade senza uscita**: una voce spenta senza il motivo, un'opzione che non cambia nulla, un
    dialogo che non dice che cosa fare dopo, un messaggio d'errore senza via d'uscita, un link a una
    sezione che non c'è;
  - voci che non dicono il vero su ciò che fanno.

  **Fatto quando:**
  - un documento in `docs/reviews/` elenca ogni punto, con una proposta;
  - Matteo ha deciso punto per punto;
  - le correzioni decise sono fatte, con i test di `feature-completeness` aggiornati, la guida e il
    `CHANGELOG.md`;
  - un test impedisce che due voci di menu o della palette chiamino la stessa azione con nomi diversi.

  **Quando**: prima del blocco delle funzionalità della candidata alla 1.0, perché cambia cose che si
  vedono. La revisione è in sola lettura e si può fare prima.

  **Stato, 14/12/2026**: la revisione è fatta (fase 6 della 0.33,
  [`reviews/REVISIONE_INTERFACCIA_0.33.md`](reviews/REVISIONE_INTERFACCIA_0.33.md): 52 punti, 1 alto) e Matteo
  ha deciso punto per punto. Le correzioni sono le fasi 6b (29 punti) e 6c (18 punti) di
  [`reviews/PIANO_0_33.md`](reviews/PIANO_0_33.md); la 6c fa il test dei nomi. Ciò che Matteo ha rimandato è
  la voce qui sotto.

  **Stato, 15/12/2026**: la 6b e la 6c sono fatte (esiti nella revisione, *Esiti della 6b* e *Esiti della 6c*). La
  voce si chiude con la 0.33; ciò che resta è nella voce qui sotto.

- [ ] **L'interfaccia: ciò che la revisione della 0.33 rimanda** (Matteo, 14/12/2026; i punti di
  [`reviews/REVISIONE_INTERFACCIA_0.33.md`](reviews/REVISIONE_INTERFACCIA_0.33.md)).
  - **A3, *Help***: *About CtrlGit* (versione, git usata, cartelle delle impostazioni e del log, con
    *Copy*), *User Guide* (la guida del tag della versione), *Report a Problem…* (le issue con la versione
    già scritta), anche nella palette. **M.**
  - **B7, il menu delle schede dei repository**: *Close*, *Close Others*, *Close to the Right*, *Reveal in
    File Manager*, *Copy Path*, *Open in Terminal*. Poi l'editor, lo strumento di merge e le intestazioni
    della sidebar. **S** per le schede.
  - **C6, macOS**: ⌘H (*Reflog*) è il *Nascondi* del sistema e ⌘Tab il cambio di applicazione. Il Reflog
    prende un altro tasto e le schede ⌃Tab. Prima va provato su un Mac (sezione *macOS* delle verifiche
    dal vivo). **S.**
  - **X4, Undo che dice che cosa annulla**: la voce si legge *Undo Commit "msg"* o *Undo Checkout of
    main*, dall'ultima voce del reflog di HEAD letta con il refresh (non per frame). È spenta con il motivo
    del core quando non si può (merge, pull, operazione in corso). **M.**
  - **X9, un menu *Branch***: *New Branch…*, *Check Out…*, *Merge into Current…*, *Rebase onto…*,
    *Delete…*, *Clean Up Branches…*. In *Repository*: *Commit…*, *Stash*, *New Tag…*, *Add Remote…*,
    *Apply Patch…*. Tutto costruito dai comandi della palette, con lo stesso motivo quando non si può, e
    la barra (A1) che tiene cinque titoli. **M.**
  - **Il resto di B1 e B2**: dopo i gruppi più visti della 6c, il nome unico, le maiuscole, i puntini e
    il rosso per tutte le voci di menu, con il test della 6c esteso a tutte. **L.**
  - **Il resto di M4**: i comandi della palette che mancano, scheda per scheda (milestone M4 della
    specifica), oltre a quelli che entrano nella 6b. **L.**
  - **Dalla 6b** (15/12/2026, esiti nella revisione), ciò che la fase ha lasciato:
    - **A7, i dialoghi**: il test delle voci spente senza motivo legge la barra e i menu contestuali, non i
      dialoghi (`prompt_modal` 17 pulsanti spenti senza `on_disabled_hover_text` vicino, `clone_repo` 6,
      `init_repo` 3, e altri). Ognuno va guardato e il test esteso ai loro file. **S.**
    - **F3, il cherry-pick di un merge** (`-m`, dalla domanda *ReplayMerge* di `prompt_modal`) non sposta la
      selezione sul commit nuovo né lo conta, come fa il cherry-pick normale. **S.**
    - **Quick Stash nella palette**: la voce *Quick Stash (Include Untracked)* c'è nei menu, un comando della
      palette no (con il resto di M4). **S.**
    - **Forget Host** delle impostazioni SSH non chiede: la proposta di B4 non lo nominava, e l'host si
      riapprende alla connessione successiva (chiedendo di nuovo la fiducia). Da decidere se chiedere. **S.**
    - **La barra in una finestra di 700 px**: le schede *Graph*, *Compare*, *Reflog* e *Changes* tagliano il titolo
      *Repository* ("Reposit"), già prima della 6b (foto `L05-hidden-banner-700.png` della revisione). A1 piega
      *View* e *Help* dentro *File*; a quella larghezza servirebbe piegare anche *Repository*, o accorciare le schede.
      **S.**
  - **Dalla 6c** (15/12/2026, esiti nella revisione), ciò che la fase ha lasciato:
    - **Il resto di B1/B2, in concreto**: fuori dai nomi di `labels.rs` molte voci hanno ancora "..." (tre punti)
      al posto di "…" e maiuscole miste (*Rename Branch...*, *Delete Branch...*, *Edit commit message...* in
      alcuni menu). Il test `tests/action_names.rs` guarda solo i nomi della tabella: va esteso a ogni voce di
      menu, con la regola R10.13. **M.**
    - **Le intestazioni di PULL REQUESTS e WORKTREES**: le voci della lista spostate lì (B6) non hanno un test e2e
      loro. **S.**
    - **I messaggi delle copie** ("Copied the relative path: …") restano neutri nello stato, non verdi:
      `is_success_status` non li conta fra i successi. Da decidere se lo sono. **S.**
    - **LFS e i `.gitattributes` delle cartelle**: `get_lfs_local_state` legge solo quello in cima, e *Lock LFS File*
      manca per un file tracciato da un `.gitattributes` di una cartella (la palette vede comunque il repository
      LFS dal suo archivio). Leggerli senza un processo, con la cache, o chiedere `git check-attr` all'apertura del
      menu. **S.**
    - **Il tag di un remote dal grafo**: l'eliminazione da un remote dal menu dell'etichetta nel grafo
      (`GraphAction::DeleteRemoteTagFrom`) non ha un test e2e suo; quella dalla sidebar sì. **S.**

  **Fatto quando** ogni punto è fatto con il suo test e la sua scheda, o Matteo lo toglie.

- [ ] **Lo scorrimento: ciò che resta da provare** (fase 2b del piano della 0.31,
  [`reviews/PIANO_0_31.md`](reviews/PIANO_0_31.md); `scroll.rs`, *Scroll Speed* in *Appearance*). La
  correzione è fatta e **Matteo l'ha provata su Windows l'08/12/2026: va bene**. Le misure dei nodi non
  hanno potuto provare:
  - un trackpad e una rotella ad alta risoluzione veri **su Wayland** (il nodo Linux ha solo Xvfb, X11):
    il guadagno di 3 sta fra GTK 4 (1 pixel per pixel) e Chromium (circa 12); una rotella ad alta
    risoluzione (scatti non discreti) arriva come pixel, circa 47 per scatto, quindi circa 140 punti per
    scatto invece di 100, e da winit non si distingue da un trackpad;
  - **macOS** (nessun nodo): lì il trackpad resta 1:1 come nelle app di Apple, solo corretto per lo zoom;
  - un **touchpad di precisione su Windows**: winit lo riceve come frazioni di scatto, come la rotella.

  **Fatto quando** Matteo l'ha provato su Linux con Wayland (Hyprland) con rotella e trackpad. Se il
  valore predefinito non va, si cambia la costante (`PIXEL_POINTS` o `WHEEL_NOTCH_POINTS`), non il
  cursore. macOS si prova quando c'è un Mac (criterio 6 della 1.0).

  **Dalla revisione mirata della 0.31** ([`reviews/REVISIONE_RELEASE_0.31.0.md`](reviews/REVISIONE_RELEASE_0.31.0.md); la revisione consiglia di correggere il 4 e il 5
  insieme, **S–M**, o di lasciarli alla prova su Wayland):
  - **minore 4, un passaggio "solo logica" di eframe fa scalare due volte la rotella** (regressione
    rara; anche nei *Limiti noti*). `crates/ctrlgit-ui/src/app.rs`, `raw_input_hook`: eframe 0.37
    (`native/run.rs:265-283`) fa un passaggio `PassMode::LogicOnly` quando un `RedrawRequested` è in
    ritardo di 250 ms o la finestra è nascosta; il hook scala gli eventi, nessun passaggio di egui li
    consuma, restano in `pending_raw_input` e al frame dopo il hook li scala di nuovo: un gesto di 20
    pixel scorre 198 punti invece di 60, uno scatto a *Scroll Speed* 200% 400 invece di 200
    (riprodotto con un e2e che simula eframe; che il percorso venga preso dal vivo è solo letto).
    Correzione proposta: il hook ricorda quanti eventi ha scalato in un passaggio dopo cui `ui()` non
    è girata e salta quei primi N (eframe li mette sempre in testa). **Fatto quando** l'e2e
    `e2e_d_a_wheel_event_kept_by_a_logic_only_pass_is_scaled_once` passa, con un commento in
    `scroll.rs` che cita `pending_raw_input`. **S**;
  - **minore 5, lo `Start` che `PixelGesture` aggiunge toglie la morbidezza allo scatto dopo**
    (regressione piccola, solo Wayland e macOS). `crates/ctrlgit-ui/src/scroll.rs:170-210`: dopo lo
    `Start` inserito egui resta `InTouch` fino a un `End` o 150 ms (su macOS con un mouse "smooth"
    fino a 1 s), e uno scatto (`Line`) che arriva lì scorre tutto nel primo frame (100 punti invece di
    31,9): succede con una rotella ad alta risoluzione su Wayland, che manda pixel senza `Start` e
    righe insieme. Correzione proposta: chiudere lo pseudo-gesto con un `End` nel frame in cui arriva
    un `Line`, o non aprirlo entro 150 ms da uno scatto. **Fatto quando** la sonda
    `e2e_d_probe_a_notch_after_pixels_without_a_start_is_smoothed` passa, oppure Matteo valuta il caso
    nella prova su Wayland qui sopra. **S–M**;
  - **minore 17, con *Una schermata alla volta* di Windows uno scatto salta righe mai mostrate**.
    `crates/ctrlgit-ui/src/scroll.rs:118-126`: `MouseWheelUnit::Page` diventa in egui l'altezza della
    finestra, non della vista sotto il puntatore; con una finestra di 900 punti e 23 righe del grafo
    visibili lo scatto scorre 900 punti e 7 righe non compaiono mai (Esplora file scorre di una
    pagina della vista). La guida dice il vero ("the height of the window"), il `CHANGELOG.md`
    promette "as Windows' own apps and the browsers do". Non è una regressione. **Fatto quando** uno
    scatto con *Una schermata* nel grafo non salta righe (la pagina di PagGiù,
    `graph/canvas.rs:2796`; per le `ScrollArea` l'altezza dell'area; **M**), oppure il CHANGELOG non
    promette più "as Windows' own apps do" per quel caso (**S**);
  - **minore 19, sospetto: il terminale a schermo intero perde distanza** (solo lettura).
    `terminal.rs:869-886` manda al massimo 10 frecce per frame ma toglie da `scroll_rest` tutte le
    righe: con i pixel × 3 senza morbidezza (`InTouch`) un gesto veloce su Wayland oltre circa 53
    pixel per frame in `less` o `vim` perde l'eccesso. **Fatto quando** un e2e del terminale a
    schermo intero con un gesto di 200 pixel in un frame scorre tutte le righe, o la prova su Wayland
    lo valuta. **S**;
  - **minore 27, sospetto: le liste scorrono il 15 % meno del grafo per scatto** (su Xvfb: grafo,
    diff e Impostazioni 200 punti per scatto, la lista *Unstaged* con 121 file circa 169; causa non
    trovata, forse Xvfb e llvmpipe). **Fatto quando** è misurato sul nodo Windows (120 file non
    tracciati, uno scatto sul grafo e uno sulla lista): se la lista scorre meno di 100 punti per
    scatto si corregge, altrimenti si scrive che è solo Xvfb. **S**.

- [ ] **Le git più vecchie della 2.39** (piano della 0.31, fase 1; decisione di Matteo dell'08/12/2026;
  fase 7 della 0.32, 13/12/2026). CtrlGit è provato dalla Git 2.39 (`RECOMMENDED_GIT`, la git di Debian 12
  e di macOS): tutti i test di `ctrlgit-core` passano con 2.39.5, 2.42.4, 2.43.7 (Ubuntu 24.04), 2.44.4,
  2.45.4 e 2.56.1 (`scripts/test-guard-with-git.sh`). Con una git più vecchia
  gira, con l'avviso sopra il grafo (mai un blocco), ma i test trovano cose sbagliate: con la 2.35.8
  falliscono 40 test su 1682 (erano 81 prima della fase 7). Nessuna LTS che CtrlGit vuole servire ha
  una git così. La voce è chiusa quando lo script passa con la git più vecchia scelta e
  `RECOMMENDED_GIT`, README, guida e avviso scendono a quella versione. Un fallimento si riproduce con
  `scripts/test-guard-with-git.sh --build <versione>` e poi `scripts/test-guard-with-git.sh <versione>`.
  (Fatti nella fase 7: il push con lease e la spiegazione di un push rifiutato scrivono `^<commit>` invece
  di `--not` su `rev-list --stdin`; una cartella in `.git/modules/<nome>` apre il sottomodulo con
  `--git-dir=.`; il tag di un tag letto con git; `stash store` controlla il commit come la 2.43;
  `range-diff` con `-c core.abbrev=no`; il passo rimesso nel todo da un hook con la 2.39 (e solo
  quello: mai un pick che git non ha potuto avviare, `rebase_rescheduled_step.rs`);
  `MERGE_TREE_TREES_GIT` è 2.45, non 2.44; i test di `status.showUntrackedFiles=false` e di `git
  merge-file --diff-algorithm` saltano dicendo perché.)
  1. **`safe.bareRepository` sotto la 2.38: sicurezza.** CtrlGit passa `safe.bareRepository=explicit`
     per non aprire un repository bare nascosto in una cartella senza `.git`; una git più vecchia ignora
     la chiave e le impostazioni di quel repository girano (`repo_trust_what_git_takes.rs`, 3 test con
     la 2.35.8). **Fatto quando** con una git sotto la 2.38 CtrlGit non lancia git in una cartella così (o
     la rifiuta prima), e i 3 test passano con 2.35.8.
  2. **Il guard negli sparse checkout sotto la 2.37.** Prima della 2.37 git non tratta come normale un
     file *Skip Worktree* presente su disco: l'elenco di ciò che va perso sbaglia
     (`working_tree_preview.rs`, 4 test con la 2.35.8). **Fatto quando** il guard segue la regola della
     git che gira (`ops::git_version`) e i 4 test passano con 2.35.8 e 2.56.1.
  3. **I casi minori sotto la 2.39** — il drop e il suo Undo con i rami impilati senza `--update-refs`
     (prima della 2.38; 8 test di `drop_commits.rs` non controllano la versione), il fetch in background
     che scrive `FETCH_HEAD` (il watcher si sveglia a ogni fetch, `refresh_ops.rs`), il clone sparse
     parziale (`large_repos.rs`), un drop fermato da un hook (`test_hooks.rs`), l'autostash di un merge
     in un `includeIf "onbranch:"` (`git_autostash.rs`), un caso del generatore (`autostash-lost` in
     `CheckoutWithAutostash`, seme `0x630f358bb779859`). **Fatto quando** ognuno fa con la git vecchia
     ciò che la guida dice, o lo dice, e il suo test passa con 2.35.8.
  4. **I test che danno per scontata una git nuova, sotto la 2.39**: il protocollo `file` nei
     sottomoduli annidati delle fixture (`submodule_management.rs`, `submodule_push.rs`: 17 test, "transport 'file' not allowed"), le
     premesse sulla cache degli untracked (`refresh_git_view.rs`, `status_choice.rs`: 3 test). **Fatto
     quando** ogni test prova il comportamento della git che gira, o salta dicendo perché, e lo script
     passa con la git più vecchia scelta.
  5. **Le git fra 2.39 e 2.45 solo su Linux.** Il nodo Windows prova la sua Git for Windows (recente);
     le git vecchie girano solo sul nodo Linux (`docs/DEVELOPMENT.md`, *Old gits on Linux only*, scelta
     della fase 7). Si rivede se un utente Windows segnala una Git for Windows vecchia.

- [ ] **La riga delle estensioni sconosciute nelle domande dei sottomoduli** (contro-revisione della
  fase 1 della 0.31, 08/12/2026). Le conferme che elencano ciò che va perso dicono, con
  un'estensione del repository che CtrlGit non conosce, che l'elenco potrebbe essere incompleto
  (`WorkingTreePreview::unknown_extensions`). Non lo dicono *Discard Submodule Changes*, *Delete
  Submodule* e *Deinitialize* (`SubmoduleDiscardPreview`, `SubmoduleWorkLost`), che hanno letture
  loro e dove git lavora anche nel repository del sottomodulo. **Fatto quando** quelle domande
  leggono le estensioni del repository e del sottomodulo (`git::extensions::unknown_extensions`) e
  aggiungono la stessa riga, con un test.

  **Dalla revisione mirata della 0.31** ([`reviews/REVISIONE_RELEASE_0.31.0.md`](reviews/REVISIONE_RELEASE_0.31.0.md)), **S** ciascuno:
  - **minore 21, *Restore File / Restore Files* e *Undo Stash Apply* non hanno la riga**:
    `crates/ctrlgit-ui/src/app/prompt_modal.rs:1512-1555` (Restore) e `:1608`
    (`undo_stash_apply_question`); il core aggiunge le estensioni a ogni anteprima
    (`working_tree_preview.rs:681`), ma `guarded_action` (`:385`) manda al guard solo discard e Hard
    Reset. Il CHANGELOG non le promette. Correzione proposta: `unknown_extensions(root)` letta sul
    thread che già legge il Restore (`restore_file.rs:61`) e il piano dell'Undo
    (`conflicts.rs:1057`), e `extensions_note` nella domanda. **Fatto quando** le due domande
    aggiungono la riga, con un test;
  - **minore 22, la guida cita la riga con un testo diverso**: `docs/USER_GUIDE.md`, "A repository
    extension CtrlGit does not know", in corsivo "*…may throw away files this list does not name…*",
    il dialogo dice "this question does not name". **Fatto quando** la frase in corsivo della guida è
    quella del dialogo, parola per parola.

- [ ] **Un URL relativo di sottomodulo con un solo remoto che non è `origin`, con git 2.45–2.50**
  (piano della 0.31, fase 1, 08/12/2026). CtrlGit risolve un URL relativo di `.gitmodules` come
  `git submodule sync` della 2.51 e successive (l'unico remoto); fino alla 2.50 git usa
  `branch.<ramo>.remote`, altrimenti `origin` (`builtin/submodule--helper.c`,
  `repo_get_default_remote`, controllato sul sorgente della 2.46.4). Con una git così e un solo
  remoto con un altro nome, dopo *Sync URL* la riga resta con ⚠ `URL ≠`: falso allarme, niente si
  perde. Il caso è saltato da `a_relative_url_is_resolved_as_git_submodule_sync_resolves_it` con git
  più vecchie della 2.51. **Fatto quando** il confronto segue la regola della git che gira (la
  versione è già nota, `ops::git_version`) e il test copre i due casi.

- [ ] **L'autostash della configurazione che chiede: ciò che la correzione di I2 ha lasciato**
  ([`reviews/REVISIONE_RELEASE_2026-12-07.md`](reviews/REVISIONE_RELEASE_2026-12-07.md), I2, corretto il 07/12/2026
  dopo la v0.30.0):
  - **il checkout di una PR chiede prima del fetch**: con `merge.autoStash` acceso e qualcosa di mezzo
    chiede sempre, anche quando poi nessun fast-forward segue (una PR su un ramo nuovo, o già
    aggiornata), e *Stash Anyway* mette nel Cestino ciò che git non avrebbe toccato (`app/actions.rs`,
    `pull_request_checkout_run`). **Fatto quando** chiede solo quando il ramo locale della PR esiste
    ed è dietro, letto dopo il fetch (il job diviso in due come per il minore 6 del pull), con un e2e;
  - **merge e rebase trascinati su un ramo non attivo**: la domanda legge ciò che è di mezzo rispetto a
    `HEAD`, non al ramo che il job attiva prima (`check_out_first`), come già il rebase dell'editor
    interattivo con un ramo da attivare; se quel ramo non ha il file, chiede e mette nel Cestino ciò
    che non si sarebbe perso. **Fatto quando** l'anteprima legge rispetto all'albero del ramo di
    destinazione, con un test core;
  - **il checkout di un remoto il cui ramo locale non è attivo**: il fast-forward avviene dopo il
    checkout del ramo locale, ma la domanda legge ciò che è di mezzo rispetto a `HEAD` (come i
    trascinamenti qui sopra; dalla contro-revisione di I2). **Fatto quando** l'anteprima legge rispetto
    all'albero del ramo locale, con un test core;
  - **il checkout di una PR con `glab` o `az`**: l'e2e copre il fetch di git (Bitbucket Data Center); i
    rami dove la CLI del servizio fa il checkout non sono provati con l'autostash (dalla
    contro-revisione di I2); e la CLI (`gh`, `glab`) può dare al ramo locale della PR di un fork un nome
    diverso da `head`, le cui `mergeOptions` la domanda allora non legge (`merge.autoStash` sì).
    **Fatto quando** un e2e con una CLI finta li copre, o il codice mostra che non passano da
    `merge --ff-only`;
  - **I3, un `git apply --3way` lanciato fuori da CtrlGit**: CtrlGit azzera i vecchi record
    resolve-undo prima del proprio `git apply --3way` (*Apply file from stash*, *Apply Patch*); dopo
    uno lanciato dal terminale, con un merge committato che ha lasciato i suoi record, *Restart
    Conflict Resolution* rimette ancora in conflitto anche quel file (nel Cestino prima). **Fatto
    quando** *Restart* fuori da un'operazione prende solo i record dei file che CtrlGit o git hanno
    messo in conflitto dopo l'ultimo commit (per esempio ricordandoli in `.git/ctrlgit/`), con un test
    core.

- [ ] **L'autostash della configurazione e I3: ciò che la revisione della 0.30.1 ha lasciato**
  ([`reviews/REVISIONE_RELEASE_0.30.1.md`](reviews/REVISIONE_RELEASE_0.30.1.md), 07/12/2026; I1 e i
  minori 1 e 2 corretti prima della release, il pull e le `branch.<b>.mergeOptions` compresi; i
  minori 3, 4, 12 e 16–18 e la domanda del pull che non nominava l'impostazione corretti nella fase 4
  del piano della 0.31). Ogni punto rimanda al suo minore:
  - **I3, i record resolve-undo** (minori 6, 7, 9 e 10; il 5, l'azzeramento prima di un `--3way` che poi
    rifiuta, e l'8, un errore di lettura che azzerava in `patch.rs`, corretti nella fase 1c della 0.34): 6, un
    apply riuscito azzera anche il record di una risoluzione non committata, come `git stash apply`
    (**Fatto quando** la guida lo dice in una riga); 7, due processi in più su *Apply file from
    stash* e uno su *Apply Patch* (**Fatto quando** senza record, il caso comune, non parte nessun
    processo: `inproc::has_resolve_undo` e `inproc::unmerged_paths`, con il conto in un test core);
    9, con un sequencer fermo dopo un pick committato a mano
    *Restart* rimette in conflitto la risoluzione già committata (**Fatto quando** *Restart* lascia
    i file la cui risoluzione è già in `HEAD`, con il test core `c5_…`); 10, l'e2e di I3 chiama
    `ops::stash_apply_file` invece del clic (**Fatto quando** un e2e clicca *Apply file from stash*
    e uno *Apply Patch*). **S** ciascuno;
  - **i processi git con "Git only"** (minore 11): con `inProcessReads` spento, o un'apertura in
    processo fallita, 1–4 processi in più prima di merge, rebase, fast-forward e checkout di un
    remoto anche senza le impostazioni (dal 07/12, con la correzione della 0.30.1, `merge.ff` è
    letto solo con l'autostash acceso: il merge ne lancia 3). Anche il pull, con qualcosa di mezzo:
    dalla correzione di I1 e del minore 2 legge `pull.autoStash` e, per un pull che fa merge,
    `branch.<b>.mergeOptions`: pull in merge da 1 a 4 processi, in rebase da 1 a 2, nel modo di git
    da 4 a 5 (se fa rebase) o 7 (se fa merge; `symbolic-ref` letto due volte), misurato dalla
    contro-revisione con `CTRLGIT_NO_INPROC=1`. **Fatto quando** un solo `git config -z
    --get-regexp` legge tutte le chiavi dell'autostash (pull compreso), con un e2e in modalità "Git
    only" che conta i processi del merge e del pull. **S**;
  - **falsi positivi rari, solo con l'autostash già acceso** (minore 13; `includeIf "gitdir:"` del
    principale in un worktree collegato corretto nella fase 1c della 0.34): `pull.twohead=resolve`,
    `includeIf hasconfig:` con
    2.35.8, il `pull --rebase` di 2.35.8 che fa solo un fast-forward. **Fatto quando** ognuno è
    corretto o scritto nei *Limiti noti*. **S**;
  - **`onbranch:` di un altro ramo con "Git only"** (dalla contro-revisione della fase 4 della
    0.31): il checkout di un ramo remoto e quello di una PR fanno il merge sul ramo locale, e la
    lettura in processo legge i file di `includeIf "onbranch:<quel ramo>"`; con `inProcessReads`
    spento (o un'apertura in processo fallita) `git config` li legge per il ramo attivo, e
    `merge.autoStash` messo solo lì non fa chiedere. **Fatto quando** anche quel caso legge i file
    del ramo del merge, o è scritto nei *Limiti noti*. **S**;
  - **due azioni uguali di fila aprono due domande** (minore 14, `git_autostash.rs`, `id:
    next_run_id()`). **Fatto quando** merge, fast-forward e rebase usano `same_as_alike()` come pull e
    stash, con un e2e del doppio clic. **S**;
  - **un'azione cliccata subito dopo potrebbe passare avanti** (minore 15: senza autostash, con la
    lista più vecchia di 3 s, merge, rebase e fast-forward passano da un thread prima della coda;
    sospetto da lettura, non riprodotto). **Fatto quando** un e2e mostra che un *Push* cliccato subito
    dopo parte dopo, o la coda prenota il posto al clic. **S**;
  - **un'azione persa senza messaggio se il repository cambia durante la lettura** (minore 19,
    `apply_read_answers`): lo stesso punto del cambio di scheda nella voce della fase 4 qui sotto.
    **Fatto quando** la barra di stato lo dice, con un e2e. **S**.

- [ ] **L'autostash della configurazione: ciò che la revisione mirata della 0.31 ha lasciato**
  ([`reviews/REVISIONE_RELEASE_0.31.0.md`](reviews/REVISIONE_RELEASE_0.31.0.md), minori 7–10; nessuno è una regressione: la 0.30.1 faceva lo stesso). Il 7
  e l'8, che perdevano un file senza domanda, sono chiusi nella fase 1c della 0.34: il 7 era già corretto dalla 0.32
  (I9: il rebase di un altro ramo non lo estrae prima, e git legge l'`onbranch:` del ramo attivo, come CtrlGit), ora
  con un test; l'8 corretto (`gitdir:` valutato con la Git directory del worktree). Restano:
  - **minore 9, la domanda del checkout di un ramo remoto finisce con "then the checkout runs and puts
    your changes back"**: `crates/ctrlgit-ui/src/app/git_autostash.rs`, `then` in
    `git_autostash_question`; l'apertura dice giustamente "After the checkout, before 'feature' is
    fast-forwarded…", la chiusura no, e per una PR che fa il fast-forward dopo il checkout (Azure
    DevOps, Bitbucket, la CLI) l'apertura dice ancora "Before the checkout" (gli e2e controllano solo
    l'inizio del testo). **Fatto quando** il testo nomina il fast-forward nei due casi e un test
    unitario controlla la frase intera. **S**;
  - **minore 10, *Finish Checking Out* lascia uno stash con un file troncato da git e un messaggio
    impreciso**: `crates/ctrlgit-ui/src/app/half_done.rs:200-211` (`AutostashPopped::UntrackedKept`)
    e la logica che tiene i file "not the version of 'origin/feature'". Scenario: `feature` aggiunge
    30 000 file, il ramo locale è indietro di un commit; checkout di `origin/feature`, *Cancel* dopo
    0,25 s, *Finish Checking Out*: il file che git stava scrivendo resta troncato e non tracciato,
    `git stash push --include-untracked` lo porta via, `checkout` e `merge --ff-only` riescono, `git
    stash pop --index` fallisce sul file riscritto; `feature` è giusto, ma resta `stash@{0}:
    CtrlGit autostash before checking out 'origin/feature'` con il file troncato, e il messaggio dice
    "your untracked files … are kept in the stash" quando l'unico non tracciato dell'utente era già
    tornato. Succede anche senza impostazioni dell'autostash. Correzione proposta: un file creato dal
    checkout interrotto e non fra le modifiche elencate prima è una scrittura a metà di git, e
    *Finish*/*Put Back* lo tolgono; se lo stash resta, il messaggio nomina solo i file che non sono
    tornati. **Fatto quando** dopo *Cancel* e *Finish Checking Out* sul repository di 30 000 file non
    resta nessuno stash, l'albero è quello di `origin/feature` con le sole modifiche dell'utente, e un
    e2e copre il file troncato. **M**.

- [ ] **L'autostash che chiede: ciò che la fase 4 ha lasciato** (fase 4 del piano
  [`PIANO_RISTRUTTURAZIONE_RESIDUI.md`](reviews/PIANO_RISTRUTTURAZIONE_RESIDUI.md), 07/12/2026,
  *Decisioni prese per la fase 4*, da rivedere con Matteo):
  - **il checkout con autostash rifiuta invece di chiedere** (`autostash_refusal`): **Fatto quando**
    nomina ciò che andrebbe perso con *Stash Anyway* e *Cancel* come il pull, e *Stash Anyway* lo
    mette nel Cestino; test core ed e2e;
  - **il rebase dell'editor interattivo**: l'editor si chiude prima della domanda, e *Cancel* perde
    il piano modificato (anche nella revisione del 07/12, minore 35). **Fatto quando** *Cancel* lascia l'editor aperto con il piano com'era, con
    un test e2e;
  - **dalla contro-revisione** (*Rebase onto*, il merge e i fast-forward chiedono dal 07/12/2026, I2;
    ciò che resta ha la sua voce qui sopra): un pull già aggiornato chiede e mette nel Cestino anche se git non farà
    l'autostash (revisione del 07/12, minore 6: poi git dice *Already up to date.* e l'app *Pull
    completed; 'x/' is in the Trash*; non corretto prima della release perché chiedere solo dopo
    il fetch divide il pull in due, più di una S), e i controlli del
    lavoro (ramo non più attivo, operazione in corso, conflitti) arrivano dopo il Cestino (**Fatto
    quando** quei controlli girano prima del Cestino, e il pull chiede solo dopo il fetch se c'è
    qualcosa da tirare); un cambio di scheda mentre la lettura gira lascia cadere l'azione senza
    dirlo (dalla correzione di I1 del 07/12 succede più spesso: ogni pull sulla lista che può essere
    vecchia passa dalla lettura sul thread, anche con *Pull with autostash* spento; **Fatto quando**
    la barra di stato lo dice); falsi positivi bassi: una cancellazione in
    stage con non tracciati al suo posto (git rifiuta da sé), file in stage nella cartella di
    mezzo (l'indice dello stash li salva), con `-u` i non tracciati della cartella di mezzo
    (**Fatto quando** non sono nominati come persi e la cartella va nel Cestino solo per ciò che
    andrebbe perso); un file *Assume Unchanged* diventato cartella nominato come `a` invece dei
    suoi file (**Fatto quando** la domanda nomina i file e la rilettura vede quelli nuovi). **S**
    ciascuna, la cartella con `-u` **M**;
  - **ciò che resta di I1** (correzione del 07/12/2026, contro-revisione): la lista a schermo
    conta come fresca se la finestra ha il fuoco, nessuna rilettura è in volo e l'ultima è di meno
    di 3 s (`FRESH_LIST`, `shown_list_may_be_old`). In quei 3 s un processo in background (la build
    di un IDE, un comando lanciato prima in un terminale) che mette una cartella con un ignorato
    dove `HEAD` ha un file non è visto, e il pull parte senza domanda come prima; così anche dopo un
    lavoro in coda nello stesso repository (un'applicazione di stash, un checkout) finito da poco.
    Il costo del `git diff` sulla lista vecchia è misurato solo per eccesso: con l'`ls-files` dello
    stash, che il pull non lancia, 146 ms su 5 000 file e 233 ms su 50 000 sotto Windows
    (`bench_stash_read`, 07/12/2026). **Fatto quando** anche un cambiamento di quei 3 s è nominato (per
    esempio un lavoro in coda o appena finito nel repository rende la lista vecchia, e il watcher
    dell'albero di lavoro, se arriva, la segna), con un e2e che cambia il disco e tira subito, e il
    costo del `git diff` è misurato su 100 000 file sotto Windows. **S–M**;
  - **dalla revisione del 07/12** ([`reviews/REVISIONE_RELEASE_2026-12-07.md`](reviews/REVISIONE_RELEASE_2026-12-07.md)), tutti **S**:
    minore 4, lo stash di un percorso dove sta un repository (`git stash push -- c/a`) dice *…could
    not clean ''c/a' mode 100644' (in use by another program)…*, nome quotato due volte e causa falsa
    (`ops/stash.rs:51`; **Fatto quando** nomina il repository di mezzo, con un test core); minore 8,
    la domanda *Stash Would Delete Files* nomina sempre *Assume Unchanged* anche senza file marcati
    (**Fatto quando** la frase c'è solo con un file marcato, con un test); minore 10, su Windows il
    nome nella domanda ha le maiuscole di git e non del disco (`Notes/` contro `notes`; **Fatto
    quando** nomina il percorso com'è sul disco, con un test Windows); minore 11, la domanda dello
    stash lancia un `git ls-files` per ogni cosa di mezzo (`working_tree_guard.rs:4083`; **Fatto
    quando** usa `command_line_batches` come i discard, con il conto dei processi in un test);
    minore 13, *Interactive rebase completed.; 'x/' is in the Trash* dopo *Stash Anyway* del
    rebase dell'editor: la punteggiatura è corretta il 07/12/2026 con il minore 1 della revisione
    della 0.30.1 (`with_the_bin_note`, test unitario), resta l'e2e (**Fatto quando** un e2e del
    rebase dell'editor con *Stash Anyway* controlla il messaggio); minore 36, il pull
    dopo *Stash Anyway* gira come lavoro in coda e salta `lfs_auto_prune()` (`messages.rs:1061`;
    **Fatto quando** lo fa come il pull senza domanda, con un e2e).

- [ ] **Hard Reset: ciò che resta del costo del guard** ([`reviews/REVISIONE_RELEASE_2026-12-06.md`](reviews/REVISIONE_RELEASE_2026-12-06.md),
  minore 7 e il resto del 6). Il minore 6 è corretto prima della release: `HEAD` e il commit letti in-process,
  le quattro letture di git in parallelo, `ls-files` + `hash-object` di I1 sostituiti da un `git
  diff` del disco contro l'indice. Sul nodo Windows (release, Defender in tempo reale spento,
  Cestino spento; 20 file modificati di cui 5 in stage, 10 non tracciati, reset al commit prima):
  5 000 file da 1 043 a 439 ms dal clic alla fine (v0.28.0 251 ms), domanda da 397 a 95 ms;
  100 000 file da 4 392 a 3 738 ms (v0.28.0 3 413 ms), domanda da 498 a 184 ms; processi git da 15
  in fila a 9, quattro alla volta. Resta: una `lstat` per file e fino a tre per cartella dei percorsi
  che il commit cambia, due volte (anteprima ed esecuzione: `big-reset`, 50 000 percorsi, 449–558
  ms per lettura su Linux); con più di 1 000 file *Skip Worktree* una `lstat` per ognuno (96 118 su
  `big-sparse`, minore 7); la misura con Defender acceso, non fatta (non si cambia la sua
  configurazione sul nodo). **Misurato nella fase 3 della 0.31**
  ([`reviews/MISURA_BASE_0.31.md`](reviews/MISURA_BASE_0.31.md) sezione 5.1, `bench_hard_reset`, lo
  stesso stato su 100 001 file): nodo Windows domanda 193 ms (4 processi), esecuzione 3 669 ms (5
  processi), di cui **3 490 ms del solo `git reset --hard`**: il guard pesa circa 0,2 s per lettura,
  il 10 %; nodo Linux 77 + 246 ms. Sotto le soglie del criterio 3 (gira su un thread): non ferma la
  1.0. Trovato nella stessa misura: **su un albero "toccato"** (date cambiate, contenuto uguale) i
  `git diff` del guard rileggono ogni file, **32 s su Windows** e circa 2 s su Linux per la prima
  lettura (poi 217–223 e 56 ms), e la domanda dell'Hard Reset aspetta tutto quel tempo: circa 5 ×
  un `git status` normale sullo stesso albero (6,1 s). Non verificato: sullo stesso nodo la voce
  diceva 3 738 ms "dal clic alla fine", la fase 3 dà 3 862 ms per il solo core (rumore, metodo
  diverso o una regressione di 0,1–0,4 s). **Fatto quando** le sonde vanno per cartella (`read_dir`), il ramo con
  più di 1 000 file *Skip Worktree* non fa `lstat` che non usa, e una misura con Defender acceso
  resta sotto il doppio di v0.28.0; numeri prima/dopo nel commit (`bench_hard_reset`, e la prima
  lettura di un albero toccato con `bench_cancel_diff_lock`, che sta entro 2 × un `git status`
  normale sullo stesso albero). **Misurato di nuovo nella fase 5 della 0.33**
  ([`reviews/MISURA_FASE5_0.33.md`](reviews/MISURA_FASE5_0.33.md), sezione 3): la domanda 191 ms, il guard
  circa 0,15 s per lettura, come prima; il `git reset --hard` da solo 5,6 s (era 3,5: è git, con ogni
  probabilità il disco del nodo). La prima lettura di un albero toccato dura **65,6 s** contro 5,9 s di `git
  status`, e la causa è trovata: un `git diff` del disco su 100 000 file toccati rilegge ogni file su un thread
  solo (28 s), `git update-index -q --refresh` lo fa su più thread (6,0 s) e dopo il `git diff` dura 0,1 s; il
  guard ne lancia due in parallelo. Rinfrescare l'indice prima porterebbe la prima lettura a circa 6 s, ma
  aggiunge un processo che scrive l'indice a ogni Hard Reset, anche su un albero non toccato: va deciso come
  farlo solo quando serve (per esempio se la lettura in processo dello stato ha trovato file solo toccati).
  Restano anche le sonde per cartella, il ramo *Skip Worktree* e la misura con Defender acceso. **S–M.**

- [ ] ***Deinitialize Submodule…* con `.gitmodules` modificato dice una ragione falsa** (stessa revisione,
  minore 12; il minore 10, la conferma di *Discard all changes* con un file *Assume Unchanged* in stage, è
  corretto il 06/12/2026 dopo la v0.29.1): con `.gitmodules` modificato e non in stage il dialogo dice che il
  commit del sottomodulo non è quello registrato e spinge a *Force* (`ops/submodule.rs:389`,
  `deinit_needs_force` prende ogni errore di `git rm -n`). **Fatto quando** il dialogo dice la ragione vera
  (`.gitmodules`) e offre *Stage .gitmodules* come *Delete This Submodule…*. **S.**

- [ ] **Con `commit.cleanup=verbatim`, `whitespace` o `scissors` nella configurazione, lo squash del
  rebase interattivo tiene i commenti di git** (anche con
  `core.commentChar=auto` e una riga `#` in un messaggio: rilettura della 0.37, 5 piani su 360; contro-revisione della correzione di I2, 06/12/2026; c'era
  già; [`reviews/REVISIONE_RELEASE_2026-12-07.md`](reviews/REVISIONE_RELEASE_2026-12-07.md), minore 27: con `scissors` CtrlGit dà byte per byte il messaggio
  di `GIT_EDITOR=true git rebase --continue`, con *# This is a combination of 2 commits.* come soggetto): anche senza conflitti, *Start* del rebase interattivo con un commit in *Squash* dà il
  messaggio `# This is a combination of 2 commits.`, perché git compone il messaggio con i commenti
  e quella configurazione non li toglie (`GIT_EDITOR=true git rebase -i` a mano fa lo stesso). Uno
  squash fermo su un conflitto, continuato, tiene anche il template dell'editor. Un `-c
  commit.cleanup=strip` sul rebase non va: toglie le righe `#` dei messaggi dei pick (`#123`).
  **Fatto quando** con quelle tre configurazioni lo squash dà lo stesso messaggio che con quella di
  default (per esempio CtrlGit compone lui il messaggio dello squash, come fa per il reword con la
  riga `exec`), con un test core per ognuna. **S–M.**

- [ ] **Rebase: processi e sonde in più per il set-aside** (stessa revisione, minori 14 e 15): ogni
  rebase lancia 3 git in più (`tracked_on_the_way`) anche senza niente da mettere da parte (740 →
  926 ms su un `main` avanti di 5 000 commit), e il set-aside fa ~12 chiamate al file system per file
  (20 000 file: ~1 s su Linux, ~7 s stimati su Windows; un `create_dir_all` per file).
  **Fatto quando** un `log --name-status --diff-filter=D` economico decide se serve il
  `--cherry-pick`, le cartelle si creano una volta, e i numeri prima/dopo sono misurati anche su
  Windows. **S–M.**

- [ ] **`GIT_NO_LAZY_FETCH` non impostato** (review 2026-12-01b, fase 1): in un partial clone una
  lettura di CtrlGit può avviare un fetch dal remote promisor (rete, attesa, credenziali) su
  un'azione che dovrebbe solo leggere. Fatto: la variabile nell'ambiente dei processi git di
  lettura (`git/exec.rs`), con i fetch voluti che la tolgono, e un test.
- [x] **Un `.git` che passa per `/proc/self/cwd` sfugge al controllo di fiducia** — fatto il 19/12/2026 (fase 8 del
  piano 0.34; trovato dalla contro-revisione della fase 7). Su Linux un `.git` (file o link) o un `commondir`, `config`,
  `config.worktree`, `hooks` o `modules` che passa per `/proc` è detto non letto, e il repository chiede *Trust This
  Repository?* (`gitdir::leads_through_proc`; le forme in
  `repo_trust__a_dot_git_that_goes_through_proc_is_asked_about`).
- [x] **Scansioni O(modifiche × submoduli) a ogni refresh** — fatto il 19/12/2026 (fase 7 del piano 0.34): la lista
  delle modifiche si scorre poche volte in tutto, con insiemi e mappe al posto delle ricerche lineari
  (`repo_refresh__the_changes_are_gone_over_a_few_times_whatever_the_submodules` conta le righe guardate). Con 300
  sottomoduli e 200 000 modifiche, su Linux: un refresh senza cambiamenti 739 → 565 ms, uno completo 1,2–1,5 → 0,76–0,79 s
  (1,5 la prima volta).
- [ ] **Finestra stretta e zoom alto** (unione del 05/12/2026 di quattro voci, più B11 della
  review 2026-12-01b, sullo stesso scenario e sullo stesso `layout_problems()`): i dialoghi con nomi
  lunghi, i colori del tema e
  tutte le pagine delle Impostazioni stanno nella finestra minima (800 px, zoom 100%) a ogni
  dimensione del font (24/11/2026: `e2e_wide_dialogs_keep_their_title_bar_over_their_content`,
  `e2e_custom_theme_hex_fields_show_their_whole_value`, `e2e_every_settings_page_fits_the_narrowest_window`),
  e il grafo tiene il suo posto (05/12/2026, `panel_widths`). Restano:
  - **Le viste principali** (05/12/2026). Un portatile full HD con la
    scala di Windows al 150 % dà 1280 × 820 punti, che con lo zoom di CtrlGit al massimo
    (`UI_ZOOM_MAX = 1.8` × `UI_ZOOM_BASE = 1.1`) diventano circa 646 × 414. Il grafo ora tiene
    `panel_widths::MIDDLE_MIN` (220 punti, quelli che le larghezze predefinite gli lasciano a 800)
    finché i due pannelli possono stringersi, fino a 140 e 200 (220 per l'elenco di Compare); prima
    la barra laterale e il pannello di destra alle larghezze predefinite non gli lasciavano niente
    (visto nella finestra vera). Con 320 il pannello di destra di una finestra da 800 perdeva i
    titoli delle sezioni ("Unstaged Files (1)" diventava "(1)"). L'editor del rebase interattivo
    regge fino a circa 130 punti (una finestra di 470). Restano, da `layout_problems()` sul
    repository dei nomi lunghi:
    - a 711 × 400 e 711 × 600 (misurati prima dei pannelli che si stringono): l'etichetta *Compare*
      in alto a destra tagliata dal bordo invece di essere accorciata; *Conflict 1: 1 line* tagliato
      nei due riquadri laterali del pannello dei conflitti e del merge tool (larghi circa 64 punti);
      a 711 × 400 la riga del comando lento della console (*12345ms*) che non entra;
    - a 646 × 414 (con il centro a 220): il menu *Repository* della barra in alto tagliato invece
      di accorciato;
    - a 470 (i due pannelli al minimo): la scheda *Changes* della barra in alto tagliata, e la
      casella *Push* sotto il messaggio di commit schiacciata in una o due lettere per riga nel
      pannello di destra a 200 punti (anche B11 della review 2026-12-01b,
      `inspector/mod.rs`).

    `e2e_layout_survives_very_long_names` controlla 646 e 470 solo per l'editor del rebase (i suoi
    testi, e i suoi testi sopra quelli dei pannelli): va esteso alle altre viste quando reggono.
  - **Le Impostazioni con lo zoom sopra il 100%**: a 120% (606 punti) e font 22 la card
    dell'account GitHub in *Cloud & Forge Integrations* esce a destra; a 150% (485 punti) accanto
    alle categorie restano circa 220 punti e quasi ogni pagina esce. Servirebbe stringere o
    nascondere la colonna delle categorie sotto una certa larghezza.
    Il test `e2e_every_settings_page_fits_the_narrowest_window` prova solo `800 / UI_ZOOM_BASE`.
  - **Barra del titolo e barra di stato**: a 727 punti e font 22 il menu *Repository*
    è tagliato (lo stesso dei 646 × 414 qui sopra); a 606 punti lo "100%" dello zoom nella barra
    di stato (lo spazio è allargato da `3943008c`, ma
    `fd_status_bar_zoom_percent_fits_its_slot_at_every_font_size` non prova 800 px al 120%).
  - `// WIP` della riga delle modifiche nel grafo (trovato il 21/11/2026 provando le schede che
    non entrano): a 1100 px con lo zoom al 150% è tagliato al bordo invece di finire con "…"
    (`graph/canvas.rs`: solo il resto passa da `paint_elided`).
- [ ] **Una sola finestra**: `ctrlgit <cartella>` (e *Open in CtrlGit* di Esplora risorse) con
  CtrlGit già aperto apre una seconda finestra, che riprende le schede dalle stesse impostazioni;
  Client B e Client A aprono la cartella in una scheda della finestra aperta (serve un canale tra i
  processi: named pipe o socket).
- [ ] **`config.json`, ciò che la fase 3 della 0.34 lascia fuori** (18/12/2026):
  - i campi di testo di Settings salvano a ogni tasto (il cursore ora salva al rilascio); con il merge un salvataggio
    costa una lettura e una scrittura (su un `config.json` di 144 KB, 1,6 ms contro 0,5 ms prima su Linux, 3,7 ms
    contro 2,0 ms sul nodo Windows);
  - `Ctrl` + rotella salva a ogni fotogramma in cui lo zoom cambia (`app/messages.rs`);
  - nessun `fsync` prima del rename: un'interruzione di corrente subito dopo un salvataggio può lasciare il file
    vuoto su alcuni file system (il backup datato c'è solo per un file rovinato letto all'avvio);
  - la barra *Settings are not being saved* sta sopra il grafo e la prima schermata, non sopra *Compare* e *Reflog*
    (come quella di *Git was not found*);
  - una finestra di CtrlGit 0.33 o precedente aperta insieme scrive ancora il file intero.
- [ ] **Impostazioni e cronologia dei messaggi, ciò che la fase 3b della 0.34 lascia fuori** (18/12/2026, dalla
  contro-revisione):
  - la lista `settings:saved` del portachiavi è riletta subito prima di scriverla, ma senza un lock fra i processi: due
    salvataggi nello stesso istante possono ancora toglierne una voce (il token resta nel portachiavi, non è più
    elencato);
  - `commit-messages.json` è letto sul thread della finestra prima del primo fotogramma: un file fra 4 e 64 MB (solo
    uno rovinato o scritto a mano: CtrlGit lo tiene sotto 1 MB) è letto, copiato e tagliato lì, e uno oltre 64 MB può
    aspettare il lock fino a 2 s; da spostare su un thread, con i messaggi che arrivano dopo;
  - un `commit-messages.json` di una versione più nuova è copiato e letto senza dirlo nella barra di stato;
  - fuori da `ctrlgit-core` i test leggono ancora la configurazione git di chi li lancia: i test unitari di
    `ctrlgit-ui` fuori dal figlio isolato degli e2e e quelli di `apps/ctrlgit` che lanciano `git` (`diff_tool_batch.rs`,
    `diff_tool_environment.rs`, `askpass.rs`);
  - otto file di test di `ctrlgit-core` spengono le letture in process con un lucchetto loro invece di
    `common::in_process_reads()` (funziona, ma sono due modi per la stessa cosa).
- [ ] **Windows: *Discard* con il Cestino, ciò che resta** (era nella sezione 2: è codice;
  [verifica 2026-12-02](reviews/VERIFICA_WINDOWS_2026-12-02.md), sezioni 5 e 9): corretti il
  02/12/2026 il rifiuto quando il Cestino non terrebbe i file, la stima
  del tempo nella domanda e *Cancel* dopo il Cestino; poi la domanda di *Discard*, *Discard all* e
  *Discard all changes* che lo dice prima del clic; nella fase 8 della 0.33 (15/12/2026, [prove
  Windows](reviews/PROVE_WINDOWS_0.33.md), sezione 2) anche il restore, *Undo Stash Apply* e i dialoghi
  dei sottomoduli, con la stima del tempo, provati dal vivo con il Cestino a 1 MB. Restano: un'azione
  che chiama il Cestino più volte è controllata pezzo per pezzo; un volume montato in una cartella e il
  criterio *RecycleBinSize* (non provati: nessun volume così sul nodo, e il criterio è di dominio). Il
  Cestino resta lento (10–25 ms a file): dopo il rilascio,
  valutare di salvare in git il contenuto scartato (un `hash-object` per tutti) con una lista
  *Recently Discarded*.
- [ ] **Lo stesso repository con percorsi scritti in modo diverso** (unione del 05/12/2026): i
  confronti sono sul testo (`same_path` in `app/large_repo.rs`, l'uguaglianza delle stringhe in
  `repo_tabs.rs`). Su Windows lo
  stesso repository da `C:\…` e da `\\localhost\C$\…` dà due schede, e un remote locale scritto in
  un'altra forma assoluta dello stesso posto (unità mappata `Z:\repo` con URL `\\server\share\repo\x`,
  nomi brevi 8.3) non combacia (verifica Windows 2026-12-02, 4.1; se costa poco,
  `GetFinalPathNameByHandle`). Più piccolo:
  - percorsi con `/` e `\` mescolati in `open_repo_tabs` (trovato il 21/11/2026, con una config
    scritta a mano): scegliere la scheda ne apre una seconda per lo stesso repository. L'app non
    scrive mai percorsi così; confrontarli normalizzati costerebbe poco.

Trovati provando i casi della fase 7 del piano dopo la review (26/11/2026):
- [ ] **Il rifiuto di un hook impostato nelle impostazioni non è riconosciuto come tale**
  (`hooks.rs`, `active_hooks`): si legge solo la cartella degli hook, quindi un `pre-commit` o un
  `pre-push` dato da `hook.<nome>.command` (Git 2.54 e dopo) che rifiuta non ha la nota con
  *Commit/Push without hooks* né il retry; resta il messaggio di git. Con Git 2.54, 2.55 e 2.56.
  Spegnerli funziona (anche con 2.54, corretto nella fase 7); manca solo riconoscerli: servono i
  nomi e gli eventi dalla config che `trust` già legge all'apertura.

Sottomoduli e repository annidati (contro-revisione del 24/11/2026 sui commit `cd270d5`..`9208f8b`,
passata Windows; plausibili, non riprodotti; il discard con `submodule.recurse` e *Sync URL* sono
corretti in `e0bbb40`):
- [x] **Il controllo dei sottomoduli prima del push legge `.gitmodules` dalla working tree** — fatto il
  17/12/2026 (fase 2b del piano 0.34: il `.gitmodules` del commit spinto più quello della working tree, la
  cartella per nome; il limite, un sottomodulo aggiunto e tolto dentro i commit spinti, è nella guida e nella
  scheda; audit 59)
  (`ops/submodule_push.rs`, `unpushed_at`, a ogni livello): git lo legge dal commit spinto
  (`submodule_from_path`). Un branch spinto che non è quello estratto (*Push To…* di un altro
  branch, un branch trascinato) e che aggiunge o sposta un sottomodulo lo fa sfuggire al
  controllo. Già così prima della fase 3 del piano dopo la review 2026-11-25 (trovato dalla sua
  contro-revisione); ora vale anche ai livelli sotto.
- [ ] **Restati dalle correzioni del 02/12/2026** (restore di file marcati, domande di git dopo
  *Cancel*; dalle due contro-revisioni): una risposta data nell'istante in cui il client askpass se
  ne va può restare nel canale e liberata senza essere cancellata dalla memoria (finestra di pochi
  microsecondi dopo `try_recv`; chiuderla con un tipo per i segreti che si cancella da sé); dopo
  *Cancel* la barra di stato mostra *Closed File in Use…* o *Checkout cancelled…*, quello arrivato
  per ultimo; con le letture in processo spente `ops::marked_paths` legge `git ls-files -v` di tutto
  l'indice per un file solo (sul thread della domanda).
- [ ] **Più di qualche centinaio di repository rotti sotto un solo percorso** (`ops/index.rs`,
  `clean_batches`): ogni `git clean` porta solo gli `-e` dei repository rotti che i suoi percorsi
  raggiungono (unione della fase 7 con la passata Windows, 26/11/2026). Un solo percorso, o
  *Discard all* su `.`, con circa 800 repository rotti non parte più a metà: dal 27/11/2026
  (`97780cdc`, `refuse_a_clean_too_long`) è rifiutato prima di ogni comando. Resta che quel discard
  è impossibile: servirebbe un `clean` per sottocartelle invece degli `-e`. Da misurare anche il costo di
  `kept_repositories` (`ops/working_tree_guard.rs`) su Windows con l'antivirus: un `read_dir` per
  ogni cartella non tracciata e non ignorata a ogni discard che pulisce (contro-revisione
  dell'unione; dal 27/11 le cartelle ignorate non si visitano più).
- [ ] **Repository embedded: quel che resta dopo la fase 2 del piano del 26/11/2026** (gravità
  bassa). Un embedded (gitlink senza `.gitmodules`) a un altro commit ora è in lista come in `git
  status`, e ogni discard dice che resta lì e quale commit estrarvi (fatto il 26/11/2026). Resta,
  per lo più perché la lista non sa quali righe sono gitlink e saperlo costerebbe al refresh di
  ogni repository: la conferma di Discard e di *Discard all* non lo nomina prima (lo dice il
  messaggio dopo, nulla si perde); il lavoro dentro un embedded fermo al commit registrato non è
  in lista (`git status` senza `--ignore-submodules=dirty` dice ` M emb`; per i sottomoduli
  dichiarati CtrlGit lo legge per la barra laterale); `diff.ignoreSubmodules=all` non lo nasconde
  (git lo nasconde; con le letture in process spente era già così); dopo un checkout annullato con
  autostash `HalfDone::written` lo conta tra i file scritti da git. Più piccoli, dalla
  contro-revisione: un embedded con `repositoryformatversion=1` e un'estensione sconosciuta, che
  git non apre, è in lista; con decine di embedded ogni tick apre ciascuno (config e HEAD), come
  fa `git status`. (`discard_files` di un embedded in stage ora dice giusto: review 2026-11-26,
  sezione 4.)

Sicurezza e flusso:
- [ ] **Il menu di un conflitto e la palette offrono *Open in <tool>* anche per un link in
  conflitto** (Basso; contro-revisione della fase 1 del piano dopo la review 2026-11-25): il
  pulsante dell'editor dei conflitti è spento con il motivo, ma il menu del file e *Git: Open
  Conflict in External Merge Tool* lo dicono solo dopo il clic (nella barra di stato, senza aprire
  lo strumento). Serve sapere che il conflitto è di link senza leggere il disco: i modi delle righe
  `u` di `git status --porcelain=v2` in `FileChange` (file della fase 2, per questo non fatto lì).
- [ ] **Marcatori di conflitto non visti in casi limite** (Basso; stessa contro-revisione):
  *Mark Resolved* salta i file binari e oltre 1023 MiB guardando il file della working tree, git
  guarda i blob: con `working-tree-encoding=UTF-16` (marcatori con NUL, già così prima) o un file
  sotto il limite che con `core.autocrlf` lo supera su disco, un file con marcatori si aggiunge
  senza avviso.

Repository enormi (dal piano Bitbucket, PR e repository enormi):
- [ ] **Storia molto lunga** (piano [`reviews/PIANO_CARICAMENTO_STORIA.md`](reviews/PIANO_CARICAMENTO_STORIA.md); analisi
  del 17/12/2026 in [`reviews/ANALISI_STORIA_GRANDE_0.34.md`](reviews/ANALISI_STORIA_GRANDE_0.34.md), **ricontrollata e
  corretta** il 23/12/2026 in [`reviews/ANALISI_F1_F6.md`](reviews/ANALISI_F1_F6.md)). Caricare il kernel fino all'ultima
  riga (1 510 633) prende 279 s nella misura della 0.34 (QA12) e 302 s il 23/12, differenza non spiegata; i 54 s scritti qui
  prima sono di 700 000 righe, non di tutto il kernel.
  - **F1 e F2 da sole non si fanno** (consiglio dell'analisi; Matteo ha scelto al loro posto i sei passi, voce
    *La storia lunga*).
    Insieme fanno il kernel in 46 s nel benchmark, non nei 25–35 stimati, ma a 300 000 commit nella finestra vera si sentono
    poco (dal 6 al 21 % secondo il gesto).
  - **Il modello a indice: F1 e F3–F6 insieme, al posto del modello di oggi e non accanto** (*L'ordine del lavoro*, punto 3). In memoria resta
    l'ossatura della storia (codice, genitori, data) e il testo si legge per le righe in vista. Stime dai pezzi misurati, sul
    kernel: *Fine* in circa 2 s e circa 0,2 GB; senza il commit-graph 18–19 s in più a ogni apertura. Costo: 138 punti del
    codice su 152 (F3 da sola 117, non i circa 60 di prima), 97 dei quali possono sbagliare senza dare errore. L'ordine delle
    righe resta quello di oggi, calcolato dal commit-graph o dagli oggetti (provato identico): QA11 non cambia. Le regole per
    il file (*shallow*, grafts, file rovinato, commit che non contiene) sono nella sezione 6 dell'analisi. Dell'analisi del
    17/12 restano validi lo scorrimento a riga più scostamento oltre circa 600 000 righe, i segnaposto e i circa 460 byte a
    riga non attribuiti.
    **Rischio più grave**: agire sul commit sbagliato (la selezione passa a un altro, un cherry-pick ne salta). I commit si
    riconoscono sempre dal codice, mai dal numero di riga. Della storia lunga sopravvivono la ricerca e, in parte, le righe condivise;
    le pagine e il rimedio al blocco no.
    **Prima di tutto** si prova, in un ramo, se un elenco leggero solo regge tutte le viste, anche quelle lette da git
    (filtro per cartella, *shallow*, SHA-256): se no, i modelli restano due e i vincoli raddoppiano. **Fatto quando** la prova
    sul grafo mostrato (passo 3 della storia lunga) passa sul modello nuovo, il codice delle pagine non c'è più, e sul kernel *Fine*
    e il salto a un commit stanno sotto 3 s con il commit-graph; e *Show in Graph* su un commit lontano porta al suo posto vero nel
    grafo intero, con sopra i commit venuti dopo (Matteo, 01/01/2027). La 0.36.0 lo faceva caricando tutta la storia: sul kernel,
    dal tag `v2.6.12-rc2` (il primo commit), 109 s e oltre 3 GB a macchina occupata, senza dire niente, e poi circa 35 s per ogni
    azione. La 0.37 oltre 50 000 commit non lo fa più: mostra il grafo da quel commit in giù, dal primo una riga sola. Un secondo
    pulsante che carica il grafo fino al commit è stato proposto e rifiutato da Matteo: aspetta questo modello. **L**, rischio alto.

  Restano anche: decidere se chiedere le firme di più schermate in un solo `git log --no-walk %G?`
  (oggi uno per schermata con un commit firmato: 516 in una corsa di 700 000 righe; `graph/canvas.rs` mette in
  `signatures_wanted` le righe in vista, `app/messages.rs` le chiede a blocchi di 128); e il percorso
  con git, dove ogni pagina è `git log --skip=N` (566 ms a N = 1 000 000).

- [ ] **Una scheda dove si è scorso resta pronta** (analisi F1–F6, 23/12/2026; dopo il passo 4 della storia lunga). Oggi
  `app/repo_tabs.rs` tiene solo le schede ferme alla prima pagina: al ritorno sulle altre si rilegge tutto, 3,1 s a 300 000
  righe (letto; tempo misurato sull'aggiornamento). Matteo scende spesso molto in basso. **Fatto quando** tornare su una scheda
  dove si è scorso non rilegge la storia, e 16 schede grandi stanno sotto un tetto di memoria deciso con la misura.
  Cambia il criterio del passo 4 sulla scheda lasciata: va aggiornato qui il suo test,
  `repo_switch_tab__e2e_a_repository_left_deep_down_keeps_no_commit_in_memory`. **S–M**.
- [ ] **Difetti trovati leggendo il codice del grafo** (23/12/2026, [inventario](reviews/ANALISI_F1_F6_dati/inventario.md),
  parte (e), con file e riga; letti, non riprodotti nell'app salvo dove è scritto). Qui quelli che nessun passo della storia
  lunga tocca, dal più utile; gli altri sono nei passi della voce *La storia lunga*. **S** ciascuno. Le quattro schede che
  dicevano il contrario del codice sono state decise il 27/12/2026 (dalla regia, prima della ricerca corretta): per D27 e D11 sono
  cambiati i testi, il codice era giusto; per D12 e D1 la scheda ha la riga **Differs**, nella milestone
  [M7](spec/roadmap.md#m7--the-graph-reaches-every-commit).
  1. ✅ **D27, impostazioni, guida e scheda dicevano che il grafo usa il commit-graph**, che in process non apre mai: i tre
     testi parlano di `git log` e della storia di un file (27/12/2026).
  2. ✅ **D12, *Search Code* su un commit scelto ma non caricato cerca in HEAD**: corretto con M7 (30/12/2026).
  3. **D8, D9, D15, la selezione con commit fuori dalle righe caricate**: con tre scelti e due caricati i dettagli mostrano
     il confronto fra i due; *Cherry-pick*, *Revert* e *Copy* saltano i non caricati, che il titolo conta; frecce e
     *Shift*+clic ripartono dalla prima riga o prendono solo il cliccato. **Fatto quando** il confronto (D8) e
     *Cherry-pick*, *Revert* e *Copy* (D9) agiscono su tutti i commit scelti o dicono quali lasciano fuori, e frecce e
     *Shift*+clic partono dal commit scelto, caricandolo, o dicono perché no (D15): un test ciascuno.
  4. **D14 (la parte di *Compare*), D31, D33, la scelta della revisione in *Compare***: guarda solo le righe caricate senza
     dirlo, prende i primi 60 trovati e solo dopo li ordina, e passa 7 caratteri del codice, che su milioni di oggetti possono
     essere ambigui (quest'ultimo da riprodurre; vale anche per *Compare with HEAD* del menu di un
     commit). **Fatto quando** ordina prima di tagliare, dice dove ha guardato e passa il
     codice intero, con un test.
  5. **D32, modifiche scelte più un commit: il pannello direbbe *2 Commits Selected*** (da riprodurre). **Fatto quando** un
     test lo riproduce ed è corretto, o è scritto qui che non succede.
  6. **D20, *Export Commit As Patch* di un merge non caricato non avvisa** che è un merge (solo dal reflog). **Fatto
     quando** la nota c'è, con un test.
  7. **D17, i commit che arrivano in cima fanno scendere le righe sotto gli occhi**, senza compensazione. **Fatto quando**
     Matteo decide se la vista deve restare ferma, e in quel caso un test lo prova.
  8. ✅ **D11 (la scheda), `branch.fast-forward` diceva «hidden otherwise»**: dice che la voce c'è anche quando la
     parentela non si sa (27/12/2026).

  **Scelte volute, non difetti**: D10 e D11, riscrittura, *Fast-forward*, *Merge* e *Rebase* offerti quando dalle righe
  caricate non si sa (git rifiuta se non si può, e nasconderli toglierebbe azioni valide); D16, al ritorno su una scheda un
  commit che potrebbe essere più in basso resta selezionato. **Smentiti**: D24, uno stash nascosto per nome (l'app passa solo
  il codice); D25, l'ordine di un cherry-pick di più commit preso dalle righe (lo decide git).

Pull request e CI (dallo stesso piano):
- [ ] PR da un fork su Azure DevOps (serve `forkSource` con l'id del repository); oggi rimanda a
  *Open on Web*. Template di Azure per branch con `/` nel nome (`release/1.0`).
- [ ] Fork della testa su un altro host o servizio come `head_repo` (`head_repo_for` confronta solo
  il path). La lista delle basi ha già tutti i remoti del servizio (`upstream`, poi quello della
  testa, poi `origin`): un selettore del remoto di destinazione a parte serve solo se Matteo lo vuole.
- [ ] Gli scope di un token GitHub classico detti prima dell'invio (header `X-OAuth-Scopes`, che
  `curl_request` non restituisce: `%header{}` di curl 7.84+).
- [ ] Un remoto Bitbucket Data Center via SSH senza account: dall'URL SSH (porta 7999) l'indirizzo
  web del server non si sa, e oggi l'API si cerca su `https://host`. Fatto: senza account, l'app
  chiede l'indirizzo web del server (un server senza token in *Cloud & Forge Integrations*).
- [ ] Aprire la build esterna (Jenkins, Bamboo) dal segno della CI invece della pagina del commit:
  scelta da fare per tutti i servizi insieme.

### Bassa priorità

- [ ] **Un branch remoto che non sta su un commit, o che nomina un tag** (01/01/2027, correzione del tag `v2.6.11`; letto, non
  riprodotto). Succede solo con un refspec scritto a mano (`refs/tags/*:refs/remotes/origin/tags/*`). Il clic su uno che nomina
  una cartella o un file lo dice subito, come per un tag, ma nel suo menu checkout, merge, rebase, solo e *Create Branch Here…*
  restano accesi e risponde Git con il suo errore. Uno che nomina un tag con messaggio resta con il codice del tag, non del
  commit: non ha l'etichetta nel grafo e un clic dice «too far» o «not in the graph». Anche *Take File from Branch…* e i campi
  di *Compare* elencano i tag che nominano un file solo, e lì l'errore è quello di Git. **Fatto quando** il menu di quel branch
  è spento con il motivo (`RepoState::on_no_commit`), quello che nomina un tag sta sul commit del tag in grafo e clic senza
  cambiare ciò che il push confronta, e i due elenchi lasciano fuori i tag di un file; con un test ciascuno. **S.**
- [ ] **Edit Remote URL e un `pushInsteadOf`** (fase 2 del piano 0.34, 17/12/2026). La finestra prende i due
  indirizzi da `git remote -v`, che scrive l'indirizzo di push già riscritto da `url.<base>.pushInsteadOf`: un remote
  senza `pushurl` si apre con *Use separate Push URL* spuntato, e *Save Changes* scrive quell'indirizzo come
  `pushurl`. Il push va dove andava, ma la regola non vale più per quel remote (anche se poi si cambia la fetch URL).
  Com'era prima della fase 2, che ha corretto solo la spunta tolta. **Fatto quando** la finestra legge
  `remote.<nome>.pushurl` invece di `git remote -v` (una lettura in più all'apertura del dialogo, fuori dal thread
  della finestra) e spunta solo un `pushurl` vero, con un test. **S.**
- [ ] **I casi rari lasciati dalla fase 2 del piano 0.34** (17/12/2026). (1) Un `~` scritto nella destinazione
  dell'archivio (e di una patch) non è la cartella dell'utente: diventa una cartella `~` nel repository; la guida dice
  di dare il percorso intero. (2) *Edit Remote URL* toglie i `pushurl` di `.git/config` (`git config --local`): uno in
  un file incluso (`include.path`) o in `config.worktree` resta, e il push non va alla fetch URL. **Fatto quando**
  il `~` iniziale si espande come in una shell, e i `pushurl` si leggono con l'origine (`--show-origin`) e si tolgono
  dal loro file o la finestra dice dove sono; ognuno con un test. **S.**

- [ ] **Un `core.worktree` relativo di un worktree collegato si risolve a testo su Windows** (contro-revisione della
  fase 1d del piano 0.34, 16/12/2026, solo lettura). In `trust.rs::working_tree_elsewhere` la cartella Git di un
  worktree collegato o di un file `.git` arriva canonica e verbatim (`\\?\C:\…`), e `join` su un percorso verbatim
  toglie `.` e risolve `..` a testo: `missing/../x` diventa `x` e un link prima di `..` non si segue, dove git (che fa
  `chdir` nel valore) fallirebbe o seguirebbe il link. La domanda di fiducia può nominare una cartella diversa da
  quella di git. **Fatto quando** il valore relativo si unisce a una cartella non verbatim (come `dunce_canonical`)
  e si risolve con `reached`, con un test su Windows. **S.**

- [ ] **Su macOS la barra di ricerca scrive *Next Match (Enter)* accanto a *Previous Match (⇧↩)*** (log del run
  `49901199056` della CI su macOS, fase 1d del piano 0.34, 16/12/2026). `code_view.rs` scrive a mano "Next Match
  (Enter)", mentre il precedente prende il nome da `keys.rs`; su macOS il tasto si chiama ↩. Non c'è uno `Shortcut`
  per Enter nella barra. **Fatto quando** anche *Next Match* prende il nome da `keys.rs` (uno `Shortcut::NextMatch`,
  con la sua riga nella pagina *Shortcuts*) e il test `flowd_the_find_bar_fits_small_windows` lo cerca così. **S.**

- [ ] **Undo di un reset rifiutato: nominare tutti i file cambiati** (contro-revisione della fase 1 del piano 0.34,
  16/12/2026). Quando `reset --keep` rifiuta, Undo e Redo riportano il messaggio di git, che nomina il primo file
  *not uptodate*: con più file toccati dopo il reset l'utente li scopre uno alla volta. Guida e scheda ora dicono
  che il motivo di git nomina *un* file. **Fatto quando** il rifiuto nomina i file che il reset ha cambiato e che
  differiscono sia da `HEAD` sia da `HEAD@{n+1}` (una `git diff` in più, solo al rifiuto), con un test in
  `tests/undo_reset.rs`. **S.**

- [ ] **La memoria dell'app, misurata** (resto della fase dei documenti allineati, 16/12/2026). Il README prometteva
  *< 60 MB RAM* senza misura; ora nessun documento dà un numero di memoria, e per la regola R2.9 non ne darà uno
  senza una riga QA misurata. Il nodo Windows non sa misurarla: il desk agent fa solo i passi di `win.sh shot`
  (clic, tasti, foto), nessuno legge la memoria di un processo. **Fatto quando** una riga di `quality.md` dà la
  memoria (working set e privata) di CtrlGit aperto su un repository nominato (per esempio quello da 100 000 file),
  misurata su Windows con una GPU vera (un passo `mem` del desk agent, o Matteo dal Task Manager sul suo PC), e il
  README la cita se serve. **S**.

- [ ] **Piccole cose viste nelle prove Windows della fase 8 della 0.33** (15/12/2026,
  [sezione 8](reviews/PROVE_WINDOWS_0.33.md)), non del criterio 4:
  - *Update All Submodules* annullato dice solo *Submodule update cancelled*, non quanti ne ha aggiornati;
  - la console conta come errore (⚠ rosso nella barra) la risposta negativa di `git rm -q -n` con cui i dialoghi dei
    sottomoduli leggono se serve *Force* ("Success (exit 1)"), e lo stderr di un comando annullato;
  - un esito parziale nel colore del successo: il discard che tiene un repository dice *Discarded the other changes…*
    in verde;
  - la domanda di *Discard All Unstaged Changes* scrive "(1 file(s))";
  - *Discard Hunk* sulla parte di file di un cambio di tipo (un repository clonato dove c'era un file) riporta
    l'errore grezzo di git ("unable to write file 'f' mode 100644: Directory not empty"), senza toccare nulla;
  - il bottone dell'intestazione *Unstaged* si chiama *Discard all* o *Discard* secondo lo spazio (da guardare nella
    review mirata della fase 10);
  - lo stato in processo di un sottomodulo cancellato e sostituito da un file (`rm -rf sub`, poi un file `sub`): git
    dice ` T sub`, CtrlGit ` T sub` più `?? sub` (di gitoxide, c'era già prima della fase 8; trovato dalla seconda
    contro-revisione): applicare `index_name_is_other` a ogni non tracciato, non solo alle cartelle.
  **Fatto quando** ciascuna è corretta o lasciata per scelta qui.

- [ ] **I tasti della finestra mentre si scrive in un campo** (fase 6b della 0.33, 15/12/2026; C7 di
  [`reviews/REVISIONE_INTERFACCIA_0.33.md`](reviews/REVISIONE_INTERFACCIA_0.33.md), lasciato per scelta). La 6b
  ferma `Ctrl+B`, `Ctrl+Shift+B`, `Ctrl+J`, `` Ctrl+` ``, F5, lo zoom, `Alt+Z` e `Ctrl+Shift+V` sotto un dialogo, come
  chiedeva la proposta. Mentre il cursore è in un campo di testo (il messaggio di commit, una ricerca) restano attivi,
  mentre `Ctrl+H` e Undo aspettano: i campi non usano quei tasti, come nelle altre applicazioni, ma la regola non è
  una sola. **Fatto quando** Matteo decide se aspettano anche mentre si scrive; se sì, il controllo `typing` di
  `app/shortcuts.rs` li copre e il test `layout.rs::app_menu_bar__e2e_the_window_keys_wait_under_a_dialog` lo prova
  anche con un campo a fuoco fuori da un dialogo.

- [ ] **I residui delle due contro-revisioni della fase 4 della 0.33** (14/12/2026), lasciati per scelta:
  - l'impronta dei riferimenti del grafo (`graph/canvas.rs::update_cache`) passa a ogni frame anche
    `tags_on_remotes`: dello stesso ordine del giro sui tag che c'era già, ma cresce con decine di migliaia di tag.
    **Fatto quando** l'impronta usa un contatore o un digest calcolato al refresh, con la misura prima/dopo su un
    repository con 50 000 tag;
  - `branch_menu::remote_row_drop` cerca `<remote>/<ramo dell'upstream>` invece di `upstream.name`: con un refspec
    di fetch non standard il ramo remoto tracciato non si trova e il menu offre solo il push. **Fatto quando** usa il
    nome vero del ramo remoto, con un test;
  - mancano due test di collegamento: il rifiuto del push dopo *Push Submodules First* letto dalla barra di stato
    (oggi solo `failed_after` è provato da solo), e il pull con upstream non `origin` fermato da un conflitto di
    rebase che legge i tag del suo remoto. **Fatto quando** ci sono, e falliscono senza le correzioni;
  - il test `branch_drag_and_drop__branches_diverged_atop_a_history_longer_than_the_page_are_said_diverged` data i
    commit di `main_longer_by` nel 2023 dopo un primo commit di oggi (la data a ritroso che ha tirato tutta la storia
    nella prima pagina nel test fratello): **Fatto quando** usa `main_longer_by_from` dopo il primo commit, come
    il fratello, e controlla ancora meno di 300 righe.
  **S.**

- [ ] **I sottomenu dei menu che nominano qualcosa sono ancora larghi quanto il testo** (fase 1 della 0.33).
  I menu di un commit, delle etichette, dei file e della sidebar sono larghi al massimo 420 punti, con le voci tagliate e
  intere al passaggio del mouse (`popup::window_sized_context_menu`); i loro sottomenu (`ui.menu_button`) no:
  *Stashes (N)* nel menu delle modifiche non salvate del grafo elenca `stash@{n} - <messaggio>`, e un
  messaggio lungo fa il sottomenu largo quanto il messaggio, fino alla finestra. Anche il menu delle
  modifiche non salvate (`graph-uncommitted-changes`) è rimasto un menu semplice. **Fatto quando** il
  sottomenu di uno stash con un messaggio di 200 caratteri non supera circa 420 punti, con il messaggio
  intero al passaggio del mouse. **S.**
- [ ] **Una cartella chiusa si apre su ciò che si è appena creato o raggiunto** (dalla ricerca della fase 4
  della 0.32, [`reviews/RICERCA_ALBERI_0.32.md`](reviews/RICERCA_ALBERI_0.32.md); letto nel codice, non
  provato). Ora che ogni repository tiene le sue cartelle chiuse, un ramo creato in una cartella di rami
  chiusa (`feature/nuovo` con `feature` chiusa), o un file aperto con *Quick Open* in una cartella chiusa di
  *Files*, non si vede dove sta. Client D apre il gruppo del ramo appena creato (8.1), Client K rivela il file
  attivo nell'albero (`explorer.autoReveal`). **Fatto quando** il ramo creato, il ramo raggiunto con la
  tastiera e il file aperto da *Quick Open* hanno la loro cartella aperta, con e2e. **S.**
- [ ] **Un ramo trascinato su un commit o su un tag** (dalla ricerca della fase 3 della 0.32,
  [`reviews/RICERCA_TRASCINAMENTO_0.32.md`](reviews/RICERCA_TRASCINAMENTO_0.32.md)). Oggi un ramo si lascia
  solo su un altro ramo, sulla riga di un remoto o sull'intestazione LOCAL; Client A offre *Reset X to
  this commit* e *Rebase X onto this commit*, Client E *update-ref* o *reset* (il ramo trascinato si
  sposta). È una funzione nuova, con la sua conferma per un reset che perde commit. **Fatto quando** un
  ramo lasciato sul pallino di un commit o sull'etichetta di un tag offre lo spostamento del ramo
  (fast-forward quando lo è, altrimenti un reset con conferma) e il rebase su quel commit, con e2e. **M.**

- [ ] **Righe di comando che crescono con la lista, rimaste** (fase 4 della 0.31: la ricerca dopo la
  correzione del rebase con 800 e più commit, che ha messo su `--stdin` o a lotti piano del rebase,
  *Interactive Cherry-Pick*, revert, stash di molti file, ricerca, rami nascosti del grafo e
  sottomoduli in stage). Su Windows una riga oltre i 32 767 caratteri non parte ("The filename or
  extension is too long"); questi casi richiedono liste che nell'uso normale restano corte:
  - `ops/patch.rs`, `working_tree_patch`: un `:(exclude,literal)` per ogni repository annidato non
    tracciato (centinaia solo in una cartella di cloni); serve una variante con l'ambiente di
    `index::git_exec_pathspecs`;
  - `ops/history.rs`, `bring_the_furthest_first`: le punte dei rami con la stessa data (un errore è
    già ignorato);
  - `ops/remote.rs`, `upload_lfs_before_push`: i tag del push (decine);
  - `bisect.rs`: i commit segnati *good* (meno di 30 in un bisect reale);
  - il messaggio di commit con `-m` (`ops/index.rs`, `ops/init.rs`): un messaggio di più di 30 000
    caratteri;
  - `repo.rs`, `add_user_history_refs`: gli hash degli stash in `get_commits` (solo i test);
  - `difftool.rs` (`git difftool` non ha `--pathspec-from-file`) e `submodule sync/update`: oggi
    ricevono al massimo due percorsi o i sottomoduli scelti;
  - `ai.rs`, Antigravity su Windows: il limite conta i byte del testo, non la riga già quotata
    (ogni `"` diventa `\"`): un diff fatto quasi solo di virgolette può ancora superarlo (dalla
    contro-revisione della fase 4; la parte del diff era così anche prima).

  **Fatto quando** ognuno passa da `--stdin`, `--pathspec-from-file` o lotti, o un test mostra che
  la lista non può crescere, con un test core da 900 elementi per quelli corretti. **S** ciascuno.

  **Dalla revisione mirata della 0.31** ([`reviews/REVISIONE_RELEASE_0.31.0.md`](reviews/REVISIONE_RELEASE_0.31.0.md)), **S** ciascuno:
  - **minore 12, una riga vuota nello standard input fa smettere git di leggere, senza errore**:
    `stdin_lines` (`interactive_rebase.rs`), usata da `replay.rs`, `repo.rs` e `cherry_pick_plan`; con
    2.39.5–2.56.1 `log`, `rev-list` e `revert --stdin` si fermano alla prima riga vuota (`printf
    'A\n\nB\n' | git revert --stdin` fa solo A ed esce con 0). Oggi nessuna lista ha elementi vuoti,
    salvo forse il ripiego di `in_graph_order`, che restituisce la lista com'è arrivata; nella 0.30.1
    un argomento vuoto dava un errore di git. **Fatto quando** `stdin_lines` rifiuta o salta gli
    elementi vuoti o con `\n`, con un test unitario: una lista con `""` in mezzo dà errore o la lista
    intera, mai una parte;
  - **minore 13, `octopus_merge_base` a lotti di 200 non dà lo stesso risultato di una sola
    chiamata**: `interactive_rebase.rs:691-709`; con un incrocio di merge e 201 punte una chiamata dà
    `X1`, i lotti `O` (2.45.4 e 2.56.1). Il risultato è comunque un antenato comune di tutti:
    `in_graph_order` può solo percorrere più storia, e `drop_plan` rifiuta comunque un intervallo con
    merge. **Fatto quando** il commento dice "un antenato comune, non sempre il più recente", o un
    test con l'incrocio controlla l'ordine del cherry-pick.

- [ ] **Ciò che il *Performance Report* non misura** (piano della 0.31, fase 2, 08/12/2026). Il
  report misura le quattro soglie del criterio 3 come sono scritte; restano fuori, con il motivo:
  - **l'apertura a freddo**: rilascia le maniglie gix e le cache di CtrlGit, ma la cache dei file
    del sistema resta calda (svuotarla chiede i diritti di amministratore), e non conta la
    creazione della scheda, il watcher e il controllo della fiducia, che girano su thread loro;
  - **la rilettura dello stato "dopo una modifica"**: il report non modifica file, quindi legge lo
    stato com'è (i due lettori guardano comunque ogni file);
  - **il lavoro vero di stage e discard**, cioè quanto aspetta l'utente e non quanto si ferma la
    finestra: il `git add` o il `git checkout -- file` sul worker, che leggono e riscrivono tutto
    l'indice (diversi MB su 100 000 file) passando da `index.lock`, proprio le scritture che
    l'antivirus aziendale scansiona; e il refresh dopo una modifica vera (quello misurato gira su
    un albero fermo). Scelto da Matteo l'08/12/2026: la fase 2 si chiude senza. La strada proposta
    (A): il vero `git add` con `GIT_INDEX_FILE` su una copia dell'indice nella cartella temporanea
    del sistema, su un file tracciato senza modifiche (nessun oggetto scritto in `.git`), e per il
    discard la stessa riscrittura più `git checkout-index --prefix=<temp>/`; il testo dice che la
    copia sta fuori dal repository (un antivirus con la cartella dei progetti esclusa la vede
    diversamente). Scartata la strada B (stage e unstage veri sul repository: riscrive l'indice);
  - **il commit, il push, il fetch, il checkout**: scrivono, e il report non cambia niente;
  - **la memoria** (l'heap del processo) e il disco (SSD o no);
  - **l'antivirus su Linux e macOS** (nessuna lettura: il criterio 3 parla di Windows);
  - **il `git status` con l'fsmonitor dell'utente**: il report fa girare `git status` come CtrlGit
    (`core.fsmonitor=false`), e lo dice; con un fsmonitor acceso quello del terminale può essere
    più veloce, e il confronto a 1,2 × è contro il `git status` di CtrlGit.
  **Fatto quando** i numeri della fase 3 e del PC di lavoro dicono se una di queste serve, e
  quella entra nel report, o la voce va nei *Limiti noti*. La fase 3 (08/12/2026,
  [`reviews/MISURA_BASE_0.31.md`](reviews/MISURA_BASE_0.31.md) sezione 6) non ne chiede nessuna: le
  soglie che passano sui nodi passano con margine (apertura 0,3 s su 3, frame 28 ms su 50, clic 13
  ms su 100), quella che non passa (lo stato su Windows) non dipende da loro; resta il PC di lavoro.

- [ ] **L'heap dopo l'uscita da Compare e il diff unificato sopra i riferimenti della skill
  `performance`** (fase 3 della 0.31, [`reviews/MISURA_BASE_0.31.md`](reviews/MISURA_BASE_0.31.md)
  sezione 4): `bench_compare_navigation` dà 12,6 MB dopo l'uscita da Compare su tutti e due i nodi,
  contro i 5 MB della tabella della skill (del 24/10/2026); `bench_workflows` dà il diff di 100 000
  righe unificato a riposo a 1,15 ms sul nodo Linux contro 1,0 ms (+15 %, una esecuzione). Nessuna
  soglia toccata. **Fatto quando** si sa se sono regressioni (la stessa misura su un commit di fine
  ottobre) o riferimenti vecchi: nel primo caso la causa è corretta o spiegata, nel secondo la
  tabella della skill ha i numeri nuovi. **S.**

- [ ] ***Restart* offerto prima di aver risolto qualcosa** (06/12/2026, seconda contro-revisione
  della fase 3 del piano dei residui; [`reviews/REVISIONE_RELEASE_2026-12-07.md`](reviews/REVISIONE_RELEASE_2026-12-07.md), minore 17: in un modify/delete
  basta spuntare un lato senza salvare, e la barra dice *Restarted conflict resolution for 1 file(s)*
  senza che niente cambi; N file nel Cestino di Windows sono secondi). Il pulsante *Restart Conflicts* e il comando della palette si
  accendono quando c'è qualcosa in stage o di modificato nell'editor; durante un merge i file uniti
  senza conflitto sono già in stage, quindi si accendono subito, e *Put markers back* manda nel
  Cestino anche i file mai toccati, perché `checkout --conflict=merge` scrive le etichette
  "ours"/"theirs" e non quelle del merge ("HEAD", il ramo). Niente si perde: è rumore nel Cestino.
  **Fatto quando** la regola guarda ciò che *Restart* rimette davvero (un file in resolve-undo, un
  file in conflitto cambiato dopo il merge, il lavoro nell'editor) e un file in conflitto mai
  toccato non va nel Cestino, con un e2e che lo vede.

- [ ] **Conflitti in coda, Cestino e commenti: i minori della revisione del 07/12/2026**
  ([`reviews/REVISIONE_RELEASE_2026-12-07.md`](reviews/REVISIONE_RELEASE_2026-12-07.md)), tutti **S**:
  - ~~minore 14~~ **fatto il 17/12/2026** (fase 2b del piano 0.34,
    `conflict_use_side__cancel_stops_a_side_and_a_restart_waiting_in_the_queue`): *Cancel* non ferma un lato o un *Restart* in coda: i due job chiamano
    `past_cancelling()` per prima cosa, quindi partono lo stesso (file riscritto e nel Cestino) mentre
    la barra dice *Cancelled* (`app/conflicts.rs:601` e `:672` alla
    revisione). **Fatto quando** il job fallisce con `GIT_CANCELLED` se il flag è già alzato,
    poi `past_cancelling()`, con un e2e che annulla mentre un lato aspetta;
  - minore 19, il piè della palette tiene *A conflict is being resolved or restarted: wait until it is
    written* dopo la fine del lavoro, a palette aperta. **Fatto quando** si ricalcola alla fine del
    lavoro, con un e2e;
  - minore 20, il lato che cancella un sottomodulo non dice che lo cancella (*Use incoming version
    (Commit 0f78439 on feature)*). **Fatto quando** il pulsante dice la cancellazione, con un e2e;
  - ~~minore 21~~ **fatto il 17/12/2026** (fase 2b del piano 0.34, il *Save* in coda porta la radice e il cambio
    di repository lo toglie, `conflict_save__a_save_waiting_in_a_repository_never_saves_in_another`):
    `merge_save_queued` non porta la radice: un *Save* confermato mentre un lato gira può
    scattare, dopo un cambio di repository, su un file con lo stesso percorso nell'altro
    (`app/graph_tab.rs:471-475`, `app/dialog_runs.rs:173`). **Fatto quando** porta la radice e scatta
    solo nel suo repository, con un e2e;
  - minore 23, il testo quando il Cestino di Windows rifiuta è grezzo (*Error:*, "the Recycle Bin refused
    the files (the Recycle Bin refused them (…))" e il Debug di Rust `Os { code: … }`). **Fatto
    quando** `trash.rs` (`describe`) dà una frase sola senza il Debug, con un test Windows;
  - ciò che resta dei minori 22 e 18 (contro-revisione della correzione, 07/12/2026): sulla barra
    di stato il messaggio che nomina il Cestino ha fino a 720 px, quindi con nomi lunghi (il nome
    c'è due volte) o una finestra stretta durante un merge (1280 px) la parte sul Cestino si legge
    solo nel tooltip (**Fatto quando** la parte sul Cestino viene prima, o il messaggio va a capo, con
    un e2e a 1280 px); il restart di un sottomodulo in conflitto con i due lati tenta ancora
    `checkout --conflict=merge`, che fallisce in rosso nella Git Console prima del ripiego
    (**Fatto quando** il sottomodulo va diritto al ripiego, con un test core che non vede comandi
    falliti);
  - minore 24, il commento di `PollPause` (`exec.rs:1295-1300`) cita i lati di un conflitto, che non
    passano più di lì; minore 33, il commento di `app/prompt_modal.rs:1573-1576` dice che il restart
    gira al clic sul thread della finestra, ora gira in coda. **Fatto quando** i due commenti dicono
    ciò che il codice fa;
  - minore 26, il prefisso della palette è `> ` con lo spazio: un Backspace lascia `>` e la ricerca
    resta sui comandi. **Fatto quando** un Backspace che lascia solo `>` torna ai file (o il prefisso è
    `>`), con un e2e; minore 34, un clic su una scheda con la palette aperta agisce solo alla chiusura
    della palette con Esc. **Fatto quando** il clic chiude la palette e cambia scheda subito (o non fa
    niente), con un e2e.

- [ ] **Documenti e messaggi del rebase: i minori della revisione del 07/12/2026**
  ([`reviews/REVISIONE_RELEASE_2026-12-07.md`](reviews/REVISIONE_RELEASE_2026-12-07.md)), tutti **S**:
  - minore 28, un `#123` scritto nel pannello resta nel commit fermo ma sparisce dallo squash che lo
    combina (lo `strip` di git, come con l'editor). **Fatto quando** il CHANGELOG e la guida lo dicono;
  - minore 29, un hook `prepare-commit-msg` che aggiunge righe `#` le lascia nel passo fermo che CtrlGit
    committa (`--cleanup=whitespace`, senza `-e`), git le toglie; solo con righe `#` nel messaggio.
    **Fatto quando** il passo fermo le toglie come git, o la voce va nei *Limiti noti* come scelta
    coerente con l'audit 16, con un test core;
  - minore 30, la skill `git-semantics` (`SKILL.md:384`) e `GIT_SEMANTICS_AUDIT.md:57` descrivono il
    continue vecchio (`-c commit.cleanup=scissors`), l'audit non ha una voce per I2 del 06/12, e il
    commento di `without_conflicts_comment` (`ops/operation.rs:89-90`) dice "before 0.29.2". **Fatto
    quando** dicono il continue di oggi e la release 0.30.0;
  - minore 31, il CHANGELOG del minore 10 del 06/12 promette che il discard della cartella non finisce
    più con *Unable to mark file*, ma la correzione è in `ops::discard_files`, che l'interfaccia non
    chiama. **Fatto quando** la frase è tolta o scritta come cambio interno.

- [ ] **Il divieto vede solo gli array letterali, e due `apply` scrivono fuori dal guard**
  (06/12/2026, contro-revisione della fase 3 del piano dei residui). `tests/working_tree_rewrites.rs`
  cerca le parole proibite dentro un array letterale: un comando costruito a pezzi (`vec!["submodule"]`
  e poi `push("update")`) o con la parola in una variabile gli sfugge; oggi nessuno lo fa, ma niente
  lo impedisce. E `git apply --reverse` (`ops/patch.rs`) e `git stash apply` (`ops/stash.rs`)
  scrivono nei file della cartella fuori da `working_tree_guard.rs`: git rifiuta da sé dove
  scriverebbe sopra modifiche non salvate, quindi non è una perdita nota, ma il divieto non li
  nomina. **Fatto quando** il divieto rifiuta anche un comando git il cui primo argomento non è
  letterale fuori da un elenco scritto di funzioni ammesse, e per `apply` e `stash apply` c'è una
  decisione scritta (nel guard, o nel divieto come eccezione con il perché), con un test che lo
  vede fallire.

- [x] **Rami tenuti da un rebase con `--update-refs` in un altro worktree** — fatto il 17/12/2026 (fase 2b del
  piano 0.34, tutta la voce come deciso da Matteo: `rebase-merge/update-refs` letto per ogni worktree, i rami
  tenuti sono un insieme per worktree, il drop non li sposta, *Clean Up* non li offre, il trascinamento non offre il
  fast-forward, la riga del worktree nomina il ramo tenuto, il worktree *prunable* è letto dal refresh; audit 59)
  (05/12/2026, provato con git 2.56). Oltre al ramo in rebase o in bisect, che CtrlGit ora tratta come checked out là
  (`gitdir::held_branch_in`), git conta come in uso anche i rami di `rebase-merge/update-refs` del
  rebase in corso: rifiuta `fetch` in quei rami, `branch -f` e `branch -D` ("used by worktree
  at …"), ma non il checkout. CtrlGit non li legge: il menu del trascinamento offre ancora
  *Fast-forward* di quel ramo, *Clean Up Branches…* lo propone, e un drop di commit lo sposta con
  `update-ref` sotto il rebase. Anche la riga del worktree nella barra laterale dice "detached"
  senza nominare il ramo in rebase. Dalla contro-revisione dello stesso giorno: un worktree
  *prunable* (cartella sparita) non è letto dal refresh, quindi il menu del trascinamento e *Add
  Worktree* non vedono un ramo che un rebase vi tiene ancora, mentre le azioni del core sì
  (`gitdir::held_branches` legge la Git directory); e `Worktree::held_branch` tiene un solo ramo
  per worktree, dove git ne conta due (il rebase di `a` iniziato durante un bisect partito da `b`).

- [x] **Nomi ambigui rimasti fuori** — fatto il 17/12/2026 (fase 2b del piano 0.34, i 9 casi:
  `ops::named_revision` nel core, `refs/tags/…` dalla UI per un tag accanto a un ramo o allo stash, *Pull From…*
  con `refs/heads/<b>`; audit 59) (05/12/2026). Corretti i rami remoti accanto a un ramo locale
  con lo stesso nome (menu, trascinamento, palette, Compare, *Add Worktree*, *Reset Local to Here*,
  *Set Upstream…*) e i tag nel confronto. Restano:
  - *Take File from Branch…* di un ramo locale `b` con un tag `b` prende il file del tag: la lista
    è quella di *Check Out Branch*, dove `refs/heads/b` staccherebbe HEAD;
  - *Range-Diff*: `new` (un ramo locale) accanto a un tag con il suo nome, e la base che sceglie
    da sé (`range_diff_base`, per esempio `origin/main`) accanto a un ramo locale `origin/main`.
  - dalla [`reviews/REVISIONE_RELEASE_2026-12-06.md`](reviews/REVISIONE_RELEASE_2026-12-06.md) (minori 1–4), tutti
    già in v0.28.0: *Create Tag Here…*, *Create Branch Here…* ed *Export Branch as Archive…* di un
    ramo `b` con un tag `b` prendono il tag (`branch_menu.rs:1692-1699`, `:1744-1746`);
    *Checkout tag 'b' (detached HEAD)* con un ramo `b` passa al ramo, e il gruppo *Tags* di *Add
    Worktree* mette il ramo (`graph/canvas.rs:962-964`, `sidebar/mod.rs:3598`, `ops/branch.rs:81`);
    *Pull From…* `origin`/`b` con un tag `b` sul remoto scarica il tag e dice che è andato
    (`ops/remote.rs:182-185`); `branch_menu::revision_of` guarda solo i tag, non `refs/<nome>`.
    **Fatto quando** ognuna nomina `refs/heads/…` o `refs/tags/…` (`branch_revision`), con un test
    per ognuna come `deleting_a_remote_branch_or_tag_never_deletes_the_other_of_its_name`.

- [ ] **Nomi oscurati da altri `refs/<x>` nelle letture di *Compare*** (17/12/2026, fase 2b del piano 0.34). Le
  azioni nominano il ramo nel core (`ops::named_revision` vede `refs/<nome>`), ma la UI sa solo di rami, tag e
  stash: un ramo `notes` o `prefetch` accanto a `refs/notes` o `refs/prefetch` è passato nudo a *Compare* e alle
  sue letture (`branch_menu::branch_revision`), dove git prende l'altro. Raro (servono nomi di ramo uguali a una
  cartella di `refs/`). **Fatto quando** la lettura dei ref dice anche le cartelle di primo livello di `refs/` e
  `branch_revision` le guarda, con un test. **S.**
- [ ] **Le pieghe di *Compare* ridate al ritorno non servono** (17/12/2026, verifica del registro nella fase 2b
  del piano 0.34): `put_repo_view` ridà `compare_collapsed_files` e `compare_closed_folders`, ma il nuovo confronto
  che il ritorno chiede (`compare_last_key = None`) le azzera. **Fatto quando** sono tenute davvero, o tolte da
  `RepoView`. **S.**
- [ ] **Il fetch in background di un repository non mostrato che fallisce non è mai detto** (18/12/2026,
  contro-revisione della fase 2c del piano 0.34): la risposta del fetch di A arrivata mentre è mostrato B salta tutto
  (`app/messages.rs`, il `continue` dopo `writes_ended`): né *Background fetch failed: …* né `auto_fetch_failing`, e il
  cambio di repository azzera `auto_fetch_failing` (`repo_tabs.rs`), quindi nemmeno al ritorno su A. Il fetch successivo
  di A lo ridice se fallisce ancora. **Fatto quando** il fallimento di A è detto nominandolo (*… (in alpha)*), o tenuto
  per il ritorno, con un e2e A → cambio → B. **S.**

- [ ] **Il rifiuto dell'Hard Reset a conferma spenta consiglia uno stash che non basta** ([`reviews/REVISIONE_RELEASE_2026-12-06.md`](reviews/REVISIONE_RELEASE_2026-12-06.md),
  minore 5): per un file **ignorato** dice "stash it with the untracked files included", che non lo
  prende (serve `--all`); seguito il consiglio, lo stesso rifiuto (`ops/replay.rs:317-320`).
  **Fatto quando** il consiglio dipende da cosa c'è (ignorati: `--all`) e un test lo segue fino al
  reset. **S.**

- [ ] **Domanda di fiducia: due testi da stringere** ([`reviews/REVISIONE_RELEASE_2026-12-06.md`](reviews/REVISIONE_RELEASE_2026-12-06.md),
  minori 22 e 24; il 23, i caratteri di formato, è corretto prima della release): un valore con
  molti spazi va a capo e la seconda metà parte dal bordo come un'altra riga (`prompt_modal.rs`,
  `one_line` promette di più); la frase "Git runs them while CtrlGit only reads the repository"
  vale anche per un hook `pre-push` o `pre-commit`, che git esegue solo al push o al commit.
  **Fatto quando** ogni riga è una riga sola (niente `.wrap()` o un rientro per la continuazione) e
  la frase distingue gli hook delle azioni; test unitari in `prompt_modal.rs`. **S.**

  Dalla revisione mirata della 0.31 ([`reviews/REVISIONE_RELEASE_0.31.0.md`](reviews/REVISIONE_RELEASE_0.31.0.md), minore 23, non una regressione): **un repository che git
  rifiuta** (versione 1 con un'estensione che nessuna git conosce) si apre con *Trust This
  Repository?*, che elenca "settings (could not be read)" fra ciò che gira senza dire che git lo
  rifiuta per `extensions.x` (`trust.rs:492-502`, scelta voluta, C1 del 25/11; 2.45.4 e 2.56.1:
  `fatal: unknown repository extension found`); dopo *Trust and Open* il repository si legge in
  processo ma ogni azione git fallisce. **Fatto quando** la domanda di quel repository dice che git lo
  rifiuta e quale estensione lo causa. **S.**

- [ ] **Il nome della cartella senza escape fuori dalla domanda di fiducia** (controrevisione del
  minore 23, 06/12/2026): la domanda mostra `r\u{202e}\u{200b}gpj.exe`, ma la barra delle schede
  (`repo_tab_bar.rs`, `repo_display_name`), che all'avvio sta accanto alla domanda, la riga di
  stato *Not opened: <name> (<folder>)* (`repo_tabs.rs`) e l'elenco dei repository fidati nelle
  impostazioni (`settings/git.rs`) disegnano il nome com'è, cioè `rgpj.exe`. Rischio basso: stanno
  prima o dopo la decisione, non dentro la domanda. **Fatto quando** i tre punti passano dallo
  stesso escape della domanda (spostato in un modulo comune) e un test e2e li controlla con
  U+202E. **S.**

- [ ] **Su Windows un `git diff` fermato con *Cancel* può lasciare `index.lock`** (controrevisione
  del minore 6, 06/12/2026; c'era già prima): `git diff` sul disco riscrive i dati `stat`
  dell'indice quando trova un file solo toccato, e su Windows *Cancel* uccide git, che non toglie
  il suo lock; `left_locks::writes_index` conta `status` ma non `diff`, così il lock resta fino
  all'offerta di 30 s dopo. Il guard dell'Hard Reset ne lancia due a ogni lettura.
  **Fatto quando** un `diff` senza `--cached` né `--no-index` conta come comando che scrive
  l'indice, misurato il costo (risolvere la cartella di git e due `stat` per ogni diff dell'app,
  anche quelli di un file a ogni selezione) e, se pesa, solo per i `diff` dei guard; test Windows
  con un *Cancel* a metà. **Riprodotto nella fase 3 della 0.31**
  ([`reviews/MISURA_BASE_0.31.md`](reviews/MISURA_BASE_0.31.md) sezione 5.3,
  `bench_cancel_diff_lock`): sul nodo Windows, 100 001 file toccati (date cambiate, contenuto
  uguale), la prima lettura del guard di un Hard Reset dura 31,8 s; un *Cancel* a 28 s (quando
  `git diff` rinfresca l'indice) lascia `index.lock` e il comando dopo che scrive l'indice fallisce;
  un *Cancel* a 0,1–24 s no. Basta un file toccato con il contenuto uguale perché `git diff`
  rinfreschi l'indice sotto il lock (anche con `GIT_OPTIONAL_LOCKS=0`): con pochi file la finestra
  è più corta, non assente (non provato). Su Linux nessuna prova è caduta nella finestra del lock:
  che `SIGTERM` lo tolga è atteso, non riprodotto. Non ferma la 1.0 (niente va perso, l'offerta dei 30 s lo toglie). **S.**

- [ ] **Su macOS *Cancel* può mancare un processo che git sta avviando in quell'istante** (run
  `51776616610` della CI, 25/12/2026, un rosso su quattro esecuzioni di
  `sync_cancel__the_wait_ends_with_the_last_process_not_with_the_two_seconds`). Causa probabile, letta nei
  sorgenti di Apple e non riprodotta (nessun Mac): il segnale a un gruppo va ai processi elencati un
  attimo prima, e uno nato subito dopo non lo riceve. `exec::stop_group` manda `SIGTERM` una volta
  sola: quel processo va avanti 2 s, poi riceve `SIGKILL` e può lasciare il suo `index.lock` (l'offerta
  dei 30 s lo toglie). Anche `SIGKILL` parte una volta sola: un processo nato in quell'istante
  potrebbe sopravvivere al *Cancel*. Il test ora aspetta che tutto sia avviato; il codice non è
  cambiato. **Fatto quando** chi nasce durante il segnale viene fermato lo stesso, senza mandare due volte
  `SIGTERM` a chi sta già togliendo i suoi lock o a un hook che rimette le modifiche, e dopo `SIGKILL`
  si controlla che il gruppo sia vuoto. Non ferma la 1.0 (macOS ne è fuori, D19). **S.**

- [ ] **Palette: dopo un comando a due passi `Ctrl+Shift+P` mette il cursore prima di `> `**
  (stessa revisione, minore 25; riprodotto due volte): quello che si scrive diventa una ricerca di
  file (`abc>`). **Fatto quando** `open()` porta il cursore in fondo e un e2e lo prova dopo
  *Interactive Rebase Current Branch onto…*. **S.**

- [ ] **Fiducia oltre il controllo all'apertura** (tolto il 30/11/2026 dal piano
  [`PIANO_RISTRUTTURAZIONE_PASSI_2_4.md`](reviews/PIANO_RISTRUTTURAZIONE_PASSI_2_4.md), che nella sezione
  *Tolto dal piano* tiene i dettagli tecnici trovati provando con Git 2.56): annullare a ogni processo
  git le chiavi che eseguono comandi per un repository non fidato esplicitamente, contro una config
  cambiata dopo l'apertura; gix senza filtri e gli hook comparsi dopo per lo stesso caso; (lo stash
  dell'utente con i non tracciati e pull/rebase con autostash che chiedono: fatti nella fase 4 del
  piano [`PIANO_RISTRUTTURAZIONE_RESIDUI.md`](reviews/PIANO_RISTRUTTURAZIONE_RESIDUI.md), 07/12/2026);
  `--end-of-options` con un tipo e un controllo che legge i sorgenti. Bassa perché nessun
  concorrente lo fa (Client K e Client L spengono git
  finché il progetto non è fidato; Client B, Client D, Client C, Client A non controllano la config)
  e le CVE note di questo tipo riguardano l'apertura, che CtrlGit già controlla.

- [ ] **Generatore: i 24 000 casi su Windows della fase 1c della 0.34** (rimandati da Matteo il 16/12/2026 per
  lasciare libero il nodo Windows; su Linux fatti sul codice finale). Un caso costa circa 4 s su Windows (60 in 242
  s con un processo), quindi 3–5 ore con 10 processi sul nodo (12 core): uno script PowerShell che lancia N copie
  dell'eseguibile di `discard_invariants_generated` con semi diversi, `CTRLGIT_INVARIANT_KNOWN=fail`, quando il nodo
  non serve ad altro. **Fatto quando** i 24 000 casi hanno girato su Windows e il risultato (classi trovate, `KNOWN`)
  è scritto nel piano o qui; una classe nuova che perde dati si corregge, le altre vengono in roadmap. **S** (tempo
  macchina).
- [ ] **Generatore: "Discarded the other changes, but …" quando niente è cambiato** (trovato dalla fase 1c della
  0.34, 16/12/2026, 1 volta in 12 000 casi e 3 nelle 24 000 finali su Linux; nessun file perso). Seme `0xbcd1ed50fca87da8`, elementi `4,5`
  (`CTRLGIT_INVARIANT_ONLY=4,5`): *Discard* dello Unstaged di una cartella `c/` con un repository annidato con
  lavoro dentro e un sottomodulo dal `.git` rotto e rinominato; il messaggio dice *Discarded the other changes, but
  'c/e4/' stayed…* quando non è cambiato niente (invariante `partly-but-nothing-changed`). **Fatto quando** il
  messaggio dice che non è stato scartato niente (o il discard rifiuta prima), con il seme come test fisso. **S.**
- [ ] **Residui della ristrutturazione** (la voce "Ristrutturazione: le protezioni in un punto
  solo", chiusa il 07/12/2026 con il piano
  [`PIANO_RISTRUTTURAZIONE_RESIDUI.md`](reviews/PIANO_RISTRUTTURAZIONE_RESIDUI.md); i passi 1–4 e
  le loro fasi sono nei piani [della review del 26/11](reviews/CODE_REVIEW_2026-11-26.md),
  [`PIANO_RISTRUTTURAZIONE_PASSI_2_4.md`](reviews/PIANO_RISTRUTTURAZIONE_PASSI_2_4.md) e in quello
  dei residui). Ciò che nessuna fase ha preso, tutto basso:
  - **il restore e *Undo Stash Apply* hanno la loro conferma** (`uncommitted_paths`, il piano
    dell'undo), non quella dei discard, anche se leggono l'anteprima del guard: unirle è estetica
    (*Fuori dal piano* dei residui). **Fatto quando** la loro domanda viene da
    `working_tree_preview` come quella dei discard (ciò che va, il Cestino, ciò che resta e perché),
    con un e2e per ciascuna;
  - **`git/inproc.rs` legge il `gitdir:` di un annidato (e `commondir`) con `trim`**, git toglie
    solo i fine riga: decide solo se lo stato va a git per reftable/SHA-256. **Fatto quando** legge
    come git (solo `\n` e `\r\n` finali) con un test su un `gitdir:` con spazi in coda;
  - **un remote locale scritto `~utente/x`** che porta dentro il working tree non conta come "questo
    repository" per la fiducia (git espande `~`). **Fatto quando** `~` e `~utente` sono espansi
    come fa git, con un test;
  - **`worktree remove --force`** (`worktree.rs`) cancella un worktree collegato con tutto
    (modifiche, non tracciati, ignorati, repository annidati) fuori dal guard: è ciò che l'utente
    chiede con *Force*, e il dialogo lo dice. **Fatto quando** Matteo decide se il dialogo debba
    nominare i repository annidati dentro (lettura del guard) o se resta così, e la voce va nei
    *Limiti noti*.
- [x] **Merge, pull, rebase, cherry-pick e bisect sopra un gitlink: il repository va come nel
  checkout** — fatto il 24/12/2026 (*La 0.35*, punto 5b, allargato da Matteo lo stesso giorno): anche `revert`, `stash
  apply` e `pop`, *Continue*, *Skip* e *Abort*. Il controllo sta in un punto solo (`over_repositories.rs`, chiamato da
  `git::exec`) e segue commit per commit che cosa git farebbe di quelle cartelle; copre anche *Branch from Stash* e le
  patch applicate come commit (`git am --3way`). Un test lo confronta con git su storie a caso: 20 157 operazioni con
  git 2.56 e circa 3 300 con ognuna di 2.35.8, 2.39.5 e 2.45.4, nessuna differenza. **Tempi** (600 sottomoduli, Linux):
  un merge 142 → 148 ms, un cherry-pick 61 → 66 ms, un rebase di 100 commit 313 → 331 ms e uno di 1000 2,42 → 2,51 s,
  senza processi git in più; un pull con un sottomodulo estratto va a passi, con 2 processi in più se fa un merge e 6 se
  fa un rebase.
  **Resta**: un bisect limitato ad alcuni percorsi, che CtrlGit non avvia, può rifiutare un passo di troppo, e
  così un merge fra due rami che si sono già uniti l'un l'altro con git prima della 2.38.
- [ ] **Un sottomodulo tolto dall'indice dove arriva un file** (CINQUEB-1, il resto, 24/12/2026; provato): dopo `git rm --cached
  lib`, che CtrlGit non offre, un merge, un pull o un rebase con autostash e lo *Skip* cancellano ancora `lib/` con il
  lavoro dentro: i percorsi si leggono solo dall'indice. **Fatto quando** sono rifiutati come gli altri, con un test, senza
  leggere tutto l'albero di `HEAD` a ogni merge. **M**, dopo la 0.35.
- [ ] **Un clone dove una serie di cherry-pick aggiunge un sottomodulo e poi lo cambia in un file** (CINQUEB-4, provato, lasciato fuori
  dalla fase 5 della 0.36): il clone, non tracciato, è cancellato con il suo lavoro. **Fatto quando** la serie è rifiutata, senza
  letture in più dove i commit non aggiungono sottomoduli. **S–M**.
- [ ] **Un clone in una cartella ignorata dove il ramo ha un file** (contro-revisione della fase
  1b della 0.34, 16/12/2026, provato con git 2.56; vale anche dentro un sottomodulo e per *Check Out Pull
  Request*, che dal punto 5b della 0.35 guardano gli stessi gitlink): dove `HEAD` non ha un gitlink, un clone in una
  cartella ignorata (`.gitignore`) è cancellato da `git checkout` senza parola quando il ramo ha un
  file a quel percorso o in una cartella tracciata sopra; uno non tracciato e non ignorato git lo
  rifiuta da sé. La fase 1b guarda solo i gitlink di `HEAD` (una `git diff-tree`). **Fatto quando**
  il checkout rifiuta anche questo, nominandolo, con un test, senza leggere le cartelle ignorate a
  ogni checkout (solo i percorsi dove il ramo scrive un file che `HEAD` non ha). **S–M** per il checkout, **M** per
  merge, pull, rebase e le altre operazioni coperte dal punto 5b. **Deciso da Matteo il 24/12/2026: dopo la 0.35.**
  Lo stesso vale per un repository fatto con `git init` dentro una cartella tracciata (CINQUEB-3): dalla fase 5 della 0.36 il
  checkout, *Reset Local* e il fast-forward che lo segue lo rifiutano. **Fatto quando** lo rifiutano anche merge, pull, rebase,
  cherry-pick e il fast-forward dal menu, che oggi costerebbero una lettura in più ogni volta.
- [ ] **R4 dentro un sottomodulo** (contro-revisione della fase 1b della 0.34, 16/12/2026,
  plausibile, non riprodotto): *Discard Submodule Changes* (`submodule.rs`, `discard_changes_in`)
  non passa `unstaged_in` del discard al messaggio: i file in stage di un repository rotto dentro il
  sottomodulo tolti dall'indice possono ancora dire "Nothing was discarded". **Fatto quando** lo
  dice come *Discard all changes* (*Unstaged the files of …*), con un test. **S.**
- [ ] **Un sottomodulo che registra un repository embedded non si toglie** (trovato dalla fase 1b
  della 0.34, 16/12/2026): *Deinitialize* e *Delete This Submodule…* di un sottomodulo con dentro
  un gitlink senza voce in `.gitmodules` falliscono con il messaggio di git (`git submodule
  absorbgitdirs`: *fatal: could not lookup name for submodule 'emb'*), prima di toccare qualcosa:
  niente si perde, la guida lo dice. **Fatto quando** l'azione dice che cosa fare (registrarlo come
  sottomodulo o toglierlo dal sottomodulo) prima di git, o lo salta in `absorbgitdirs`, con un
  test. Plausibile, non riprodotto, stesso codice: un repository bare in una cartella tracciata del
  sottomodulo va nel Cestino intero (`kept_repositories`), file tracciati compresi, e allora
  `deinit` senza *Force* rifiuta dopo il Cestino ("local modifications"); **Fatto quando** il
  Cestino ne prende solo i file non tracciati, o la voce si chiude provato che non succede. **S.**
- [ ] **La lista dell'app mostra un repository al percorso di un file come cancellato e non
  tracciato** (trovato il 07/12/2026 dalla fase 6 del piano
  [`PIANO_RISTRUTTURAZIONE_RESIDUI.md`](reviews/PIANO_RISTRUTTURAZIONE_RESIDUI.md), insegnando al
  generatore quella forma). Un file committato sostituito da un repository con un commit allo stesso
  percorso: `git status` dà ` T f`, la lettura in processo (gix, `repo::working_status`) ` D f` e
  `?? f/` (senza `?? f/` se la cartella è ignorata). Niente si perde: i discard di ognuna delle due
  righe tengono il repository e lo nominano (`tests/discard_in_the_way.rs`, anche con le righe
  dell'app), ma la lista non è quella di git e la riga `?? f/` invita a fare *Stage* di un
  repository come cartella. Il filtro `the-apps-list-shows-a-repository-at-a-files-path-as-deleted-and-untracked`
  di `KNOWN` lo tiene fuori dalla corsa (452 e 303 violazioni nelle due corse da 12 000 casi della
  fase 6, tutte di questa forma; la forma in stage, `T  f`, git e l'app la danno uguale).
  **Fatto quando** la lettura in processo dà ` T f` come git (o ripiega su git per quel percorso),
  il filtro è tolto e un seme è un test fisso. Anche il CHANGELOG scrive ` T a` per questa forma, ma
  con git 2.56 e un clone nella radice due agenti hanno visto ` M a`
  ([`reviews/REVISIONE_RELEASE_2026-12-07.md`](reviews/REVISIONE_RELEASE_2026-12-07.md), minore 32): **Fatto quando** anche la sua frase dice ciò che git
  dà nei due casi.
- [ ] **Un repository al percorso di un file: ciò che resta** (contro-revisione della fase 6 del
  piano [`PIANO_RISTRUTTURAZIONE_RESIDUI.md`](reviews/PIANO_RISTRUTTURAZIONE_RESIDUI.md),
  07/12/2026; niente si perde):
  - in un checkout sparse con il file fuori dal cono, un repository messo al suo percorso fa
    rifiutare *Hard Reset* e gli stash, ma git lì non lo cancella (`unable to unlink … Is a
    directory`): un rifiuto di troppo. **Fatto quando** il guard sa che git salta un percorso fuori
    dal cono marcato *Skip Worktree* (o la voce si chiude come prudenza voluta), con un test;
  - *Discard Submodule Changes* con un file del sottomodulo sostituito da un repository lo tiene ma
    lo dice due volte ("… is a repository of its own…" e "'sub/f/' stayed: …"). **Fatto quando** lo
    dice una volta, con un test;
- [ ] **Generatore: "fatto in parte" accanto a un sottomodulo dal `.git` rotto** (trovato il
  07/12/2026 dalle corse lunghe della fase 6, c'era già alla base: provato con il guard della base).
  *Discard All Unstaged* a Cestino spento, con un sottomodulo spostato dal `.git` rotto non dato
  (git status rifiuta, la lista è quella dell'app) e un repository che resta: niente cambia ma il
  messaggio dice *Discarded the other changes, but …* (invariante `partly-but-nothing-changed`, la
  classe 8 per un'altra strada). Semi `0xe81c2b163a26dcc4` (elementi `2,3`: un repository bare in
  `a/b/`) e `0xf743afaa16111cc4` (elementi `0,1`: un file diventato cartella con un repository).
  Visto 2 volte in 24 000 casi. **Fatto quando** quel discard dice *Nothing was discarded* e i semi
  sono un test fisso.
- [ ] **Generatore: nessun invariante per un file detto perso che resta** (trovato il 07/12/2026
  dalla fase 5). Un file *Assume Unchanged* con una modifica in stage, dato con la sua riga e con
  la cartella in un discard verso `HEAD` (solo API), era detto perso e restava com'era; il
  generatore l'ha visto solo quando un repository tenuto faceva dire "fatto in parte" a un
  discard che non cambiava niente (seme `0x22e5493e832a8a92`, corretto dalla fase 5). Senza quel
  repository il caso passa. **Fatto quando** il generatore controlla che ogni file che
  l'anteprima dà per perso (o per il Cestino) sia cambiato dopo un'azione fatta, con le eccezioni
  documentate, e una corsa lunga con `CTRLGIT_INVARIANT_KNOWN=fail` non trova altro (o ciò che
  trova è in roadmap).
- [ ] **Punti aperti della review 2026-12-01** (sezione 12 di
  [`CODE_REVIEW_2026-12-01.md`](reviews/CODE_REVIEW_2026-12-01.md), dai rapporti delle fasi; le due
  domande sui sottomoduli, decise e corrette il 02/12/2026, sono in `GIT_SEMANTICS_AUDIT.md`, 51):
  - fiducia (fase 1), da osservare nell'uso (comportamenti voluti, review 2026-12-01b): se la domanda
    su un `help.autocorrect` globale che esegue il suggerimento con alias locali, su un
    `core.hooksPath` globale relativo (`.githooks`, `.husky`) dove il repository traccia hook, sulle
    Git directory rimaste sotto `.git/modules/` o sui repository incorporati con hook propri dà
    fastidio, aprire una voce precisa. Un sottomodulo o un annidato con il `.git` rotto ora fa
    fallire le letture invece di
    leggere il repository sopra;
  - sottomoduli (fase 2): con il Cestino spento un file salvato
    nella cartella di un sottomodulo non estratto dopo la lettura di *Delete This Submodule…* va senza
    essere nominato (come per un sottomodulo estratto); non misurato: a Cestino spento il dialogo di
    *Discard Submodule Changes* fa un `git ls-files --ignored` per ogni blocco di righe di comando, una
    riga per file sotto una cartella ignorata grande, e l'anteprima è clonata a ogni frame; il
    generatore non ha ancora la forma del sottomodulo non estratto con file nella cartella né quella
    della cartella ignorata riscritta;
  - discard e restore (fase 3): un file valido che contiene `�` alla lettera nasconde un nome non
    UTF-8 con la stessa lettura (B1, da decidere sui byte); un repository annidato in una cartella con
    nome non UTF-8 fa rifiutare il discard anche se git lo terrebbe; domanda a Cestino spento e
    Cestino acceso dopo: il discard rifiuta con *changed since the question* (già così prima); il
    restore e *Undo Stash Apply* leggono il Cestino al momento in cui girano (B2 copre i discard e i
    dialoghi dei sottomoduli); M1 su *Undo Stash Apply* (un file aggiunto dallo stash e poi marcato
    *Skip Worktree*), teorico; un `.git` vuoto sopra un file tracciato fa rifiutare il discard già
    nella domanda; M4 e B4 non toccano *Discard all changes* del grafo;
  - lista in processo (fase 4): una riga `?? path` per un percorso dell'indice non marcato o *Skip
    Worktree* (un annidato al posto di un file tracciato, un link o un file al posto di un gitlink),
    che git non mostra; un `.gitignore` *Skip Worktree* diventato cartella letto dall'indice; solo
    Linux con `core.ignoreCase=true`, un file tracciato `cfg` e un `Cfg` non tracciato dove c'era la
    cartella di un file marcato mostrano `?? Cfg`; alcuni ritorni a git inutili (sicuri, più lenti):
    un `.gitignore` marcato che non è un file, una cartella di soli file marcati sostituita da un link
    con `ignoreCase=false`, una cartella di soli gitlink marcati;
  - unione (fase 4b): nessun test e2e controlla che *Discard Submodule Changes*, *Delete This
    Submodule…* e *Deinitialize* passino al loro job il Cestino che hanno detto (il core sì).

- [ ] **Punti aperti della review 2026-12-01b** (sezione 12 di
  [`CODE_REVIEW_2026-12-01b.md`](reviews/CODE_REVIEW_2026-12-01b.md), i bassi di prima e i rapporti
  delle fasi):
  - interfaccia, di prima (visti nella finestra vera): un repository cancellato mentre è aperto tiene
    grafo e modifiche a schermo (B8; dalla fase 3 della 0.36 la barra dice che non è più un repository, e ogni
    azione è rifiutata); nel merge tool, a 1280 px,
    il nome del file nell'intestazione diventa "…" (B9, `inspector/conflict_merge/render.rs:337`), e
    le note delle risposte dell'AI aperte, o uno strumento stretto, spingono l'Output sotto la
    finestra (B10, `render.rs:179`); B11, *Push* a una lettera per riga, è nella voce *Finestra
    stretta e zoom alto*;
  - apertura e fiducia (fase 1): una seconda cartella il cui `.git` file (`gitdir:`) nomina un Git
    folder già fidato per sempre ne eredita la fiducia, senza controllo: da decidere se controllarla
    o chiedere; `Esc` sulla domanda all'avvio ora è *Don't Open*, che toglie
    per sempre scheda e ultimo repository: un `Esc` di riflesso li perde (scelta della review, M3 e
    B5, da vedere nell'uso);
  - sottomoduli (fase 2): con `submodule.recurse=true` dell'utente un normale `git checkout` riscrive
    i file nella cartella di un sottomodulo non estratto (fa così git; c'era già); il controllo dei
    file dell'utente non vede un sottomodulo annidato quando il commit registrato non è ancora
    scaricato (git lo scarica durante l'aggiornamento); le regole nuove (la cartella non vuota di un
    sottomodulo non clonato rifiutata, la regola dei gitlink sull'indice, *Deinitialize* e *Delete*
    che mettono il lavoro nel Cestino) vanno scritte nella skill `git-semantics` e in
    `GIT_SEMANTICS_AUDIT.md`;
  - discard in uno sparse checkout (fase 3): con le letture in processo spente ogni discard nel
    Cestino lancia un `git config` in più anche fuori da uno sparse checkout; con lo sparse index un
    file scritto in una cartella collassata fa sempre il ripiego su git (due `git config` e un
    `ls-files`); con le letture in processo accese la domanda nomina come perso un file fuori dai
    pattern che non è su disco (di prima); la regola (il segno *Skip Worktree* tolto prima del
    Cestino) va scritta in `git-semantics` e in `GIT_SEMANTICS_AUDIT.md`;
  - interfaccia (fase 5): la scheda *Compare* senza repository lancia git e dice *Failed to start git
    process* (di prima; la guida dice che la prima schermata non lancia git); nelle intestazioni della
    barra laterale `Tab` va dal titolo all'occhio e poi a `+`, da destra a sinistra; i campi di testo
    larghi quanto l'area in `operation_panel_actions_scroll` e `create_pr_body` restano sotto la barra
    di scorrimento per gli ultimi 10 pt.

- [ ] **Visti nella finestra vera il 01/12/2026** (prove a schermo di `main` `da18d67` dopo la
  review 2026-12-01, su Xvfb; screenshot non conservati; tutti piccoli, quasi tutti di prima; il
  badge *Changes*, le intestazioni troncate e *Open This Submodule* con l'errore grezzo di git sono
  corretti lo stesso giorno, `ea4dc68` e `856a6ee`):
  - *Locally Ignored Files* con due righe o più si apre tagliata in fondo al pannello (la barra di
    scorrimento si vede solo passandoci sopra); ricontrollato il 01/12/2026 (review 2026-12-01b):
    ormai solo a 800×500;
  - con il ctrl-clic una riga tolta dalla selezione resta evidenziata finché il suo diff è a
    schermo (il conteggio è giusto);
  - le domande che rifiutano (repository bare, nome non UTF-8) cominciano con *Nothing was
    discarded:*, al passato, prima di aver provato; la nota *Assume Unchanged* dice "which no list
    of changes shows" anche quando *Staged Files* lo elenca;
  - su un sottomodulo non estratto *Show in File Manager* e *Open in Terminal* sono spenti anche se
    la cartella c'è; dopo *Delete This Submodule…* la riga in stage ha l'icona di un file, non del
    sottomodulo;
  - la domanda di *Discard Submodule Changes…* a Cestino spento è goffa ("3 ignored files of yours
    where the commit recorded here has files are deleted: no commit has them, as going back writes
    over them"), e la barra dice "wrote over" per un file che git ha cancellato per rimettere una
    cartella;
  - dopo il sì su un `.git` rotto la finestra mostra un repository vuoto, "Working tree clean",
    senza dire che git non lo usa, e rilancia circa 15 comandi che falliscono a ogni refresh; in
    un `.git` file che non nomina niente il pannello dice "Git doesn't know your name and email
    yet" (falso) e la barra "Repository refreshed";
  - la scheda *Files* della barra laterale non elenca un file *Skip Worktree* presente su disco;
    il messaggio del restore rifiutato stampa l'id del commit di 40 caratteri;
  - i messaggi della barra di stato spariscono dopo circa 5 s e a 1280 px sono troncati: il testo
    intero solo nel tooltip.
  - restati dalle correzioni di quelle prove (stesso giorno; una cartella che non è un repository
    non si apre più come un repository vuoto, e *File > Open* e il trascinamento su un `.git` link
    verso il nulla fanno la domanda di fiducia, review 2026-12-01b): `ctrlgit repo/.git/worktrees/wt` apre
    il working tree principale e non il worktree `wt` (il file `gitdir` di quella cartella lo dice);
    un `.git` link a un Git
    folder separato, dato all'avvio, è detto "bare";
  - un file *Assume Unchanged* con una modifica in stage e già cancellato dal disco, dopo *Discard
    all changes*, è marcato di nuovo e resta mancante, nascosto da `git status` (il segno nasconde
    le cancellazioni), dove `git reset --hard` lo rimetterebbe: come un file marcato e cancellato
    senza modifica in stage, ma la domanda non lo nomina; da decidere.

- [ ] **Punti aperti delle correzioni della review 2026-11-26** (sezione 12, righe delle fasi;
  quelli della ristrutturazione sono nella sua voce, in *Alta priorità*; l'unstage non contato da
  *Discard all changes* è corretto dalla fase 1b della 0.34):
  - un repository con un sottomodulo illeggibile chiede la fiducia all'apertura (fase 3; scelta:
    "not read is not safe", `trust.rs`; da decidere se saltarlo come fa git);
  - in una selezione multipla un repository embedded non si riconosce come tale (solo dal diff
    della riga sola); `read_once_then` distingue le letture per nome, non per argomenti; con *Quit
    when finished* l'app esce con il dialogo messo da parte di nuovo a schermo; un file scelto con
    *Ctrl+O* apre l'editor sotto un dialogo (non agisce su un altro repository) (fase 4);
  - con Git 2.54 un fetch che entra nel clone di un sottomodulo non estratto non ne spegne gli hook
    per nome; Undo e Redo del drop della radice leggono il reflog di ogni ramo fuori dalla storia di
    prima (un processo per ramo, solo in quel caso); l'id di uno stash nella barra laterale è di 7
    caratteri, quello della barra di stato segue `core.abbrev`; *Finish* con lo stash in conflitto
    resta un errore e non aggiorna i sottomoduli dopo il checkout (fase 5);
  - con *Also delete its clone* e il Cestino spento, la storia di un annidato con il `.git`
    cartella, spostata nel clone da `absorbgitdirs`, va con il clone (fase 5b; fa così git: da
    decidere se dirlo nella conferma);
  - un *Restore* fermato dopo il Cestino dice "took the files to discard" (il testo è quello dei
    discard, `Guard::finish`; verifica su Windows di `5a11300`).

- [ ] **Il difftool con molti file su Windows**: mette tutti i percorsi scelti su una riga sola,
  senza lotti (passata Windows del 26/11/2026). **Misurato nella fase 3 della 0.31**
  ([`reviews/MISURA_BASE_0.31.md`](reviews/MISURA_BASE_0.31.md) sezione 5.4,
  `bench_difftool_paths`): sul nodo Windows parte con 834 percorsi di 28 caratteri e non con 835
  ("The filename or extension is too long. (os error 206)"); in generale circa 32 700 / (lunghezza
  del percorso + 11), cioè circa 460 file con percorsi di 60 caratteri. Niente va perso (l'errore è
  nella barra di stato); non è una soglia del criterio 3. **Fatto quando** *Open in Diff Tool* con
  più percorsi di quanti ne stanno su una riga li passa a lotti (più `git difftool` in fila) o con
  un `--pathspec-from-file`, e `bench_difftool_paths` sul nodo Windows apre 5 000 percorsi. **S.**
- [ ] **Il rifiuto di un percorso con `:`** (`contained`, `Refusal::Outside`): per `docs/C:x` (uno
  stream o un'unità, rifiutato dalla passata Windows del 26/11/2026) il messaggio dice "(a symbolic
  link)".
- [ ] Un push su HTTP la cui connessione cade (fase 7 del piano dopo la review, provato con un
  server finto): git scrive "RPC failed; curl 52 … the remote end hung up unexpectedly" e poi
  "Everything up-to-date", che CtrlGit mostra in coda all'errore così com'è; nessuno stato resta a
  metà. Con `http.postBuffer` piccolo (invio a pezzi) git invece resta in attesa finché si preme
  *Cancel*. Si potrebbe togliere quella riga da un push fallito.
- [ ] Menu dei rami (review 2026-11-25, fase 7, B22): `popup::within_window` tronca con "…" tutto il
  menu, note comprese. Fatto: le note vanno a capo, si troncano solo le voci.
- [ ] Corsivo nell'anteprima Markdown (passata Windows del 24/11/2026): l'inclinazione sintetica di
  egui fa sembrare la parola in corsivo attaccata alla successiva ("*throwaway* repo"). Servirebbe
  un font corsivo vero.
- [ ] *Conflict Preview* sotto la dimensione minima (review 2026-11-16, W21): a 400×300
  (ottenibile solo con `MoveWindow`) esce in alto e in basso, pulsanti compresi. Dal 26/11/2026
  (`3943008c`) il corpo sta in `dialog_body` con i pulsanti fissi in fondo: resta da provarlo a
  quella misura (sessione Windows).
- [ ] Rami impilati detti prima del rebase (review 2026-11-16, B20): oggi la barra di stato
  nomina i rami spostati da `--update-refs` dopo il rebase. Dirlo prima chiede di leggere i rami
  sui commit da riapplicare (un processo git in più a ogni rebase), sul thread del rebase.
- [ ] Anteprima Markdown (review 2026-11-18, fase 9): la barra orizzontale di una tabella larga è
  sotto la sua ultima riga, e in una tabella più alta della vista si scorre di lato solo con
  `Shift` e la rotella o un trackpad; `Space` / `Shift+Space` e `←` / `→` per una tabella larga
  non ci sono (non chiesti).
- [ ] Prestazioni (review 2026-11-18, sezione 9): una riga di tabella larga dell'anteprima
  impagina tutte le sue celle al primo frame in cui entra in vista (salto a un titolo 2,1 ms di
  mediana su 60 tabelle da 24 colonne, contro 0,7): impaginare solo le colonne vicine alla vista.
  L'editor dei conflitti resta 0,15–0,2 ms sopra `a5881d7`, metà non attribuita (l'`interact` di
  Compare e il frame vuoto di M29 sono nei limiti noti).
- [ ] Scorciatoie personalizzabili: oggi *Settings → Shortcuts* è solo un promemoria.
- [ ] Dividere un commit in più commit (Client A, Client I): oggi solo a mano, con *Edit*
  nell'editor del rebase.
- [ ] Controllo ortografico del messaggio di commit.
- [ ] Interfaccia in altre lingue (italiano per primo).
- [ ] Tema ad alto contrasto: un preset in `theme.rs` che passi le verifiche di contrasto WCAG già
  scritte (`theme.rs`, test del contrasto).
- [ ] Pageant su Windows; app OAuth di CtrlGit con device flow per GitHub e GitLab (rimandati
  per scelta: oggi l'accesso dal browser passa da Git Credential Manager).
- [ ] **AI, da ripensare per ultima** (decisione di Matteo, 15/11/2026): spiegare un commit e
  scrivere la descrizione di una PR, ma prima rivedere tutto l'AI di CtrlGit insieme: se i limiti
  di contesto (quanto diff si manda) hanno ancora senso con i modelli di oggi; il controllo dei
  segreti prima dell'invio, che è fondamentale; e la finestra dei conflitti risolti dall'AI, oggi
  poco bella da usare. Nessuna funzione AI nuova finché non è deciso. Gli interruttori (AI accesa o
  spenta, per funzione) e l'avviso prima di ogni invio sono nel piano UI del 17/11/2026, punto 15:
  sono solo il controllo, la revisione resta qui.
  Dalla fase 2 della 0.33 (i modelli chiesti al servizio, 14/12/2026), da guardare in questa revisione:
  - **OpenAI**: la guida dei modelli dice che sono "disponibili con la Responses API", e non nomina più Chat
    Completions, che CtrlGit usa. Un modello della lista potrebbe non rispondere a `/chat/completions`: va
    provato con una chiave vera, e nel caso si passa a `/responses` per l'API di OpenAI (non per i servizi
    compatibili).
  - **Anthropic**: la documentazione chiama `x-api-key` un "legacy fallback" di `Authorization: Bearer`, e
    la versione corrente è `2026-10-21`; CtrlGit manda `x-api-key` e `anthropic-version: 2023-06-01`, che
    oggi funzionano ancora.
  - **Ollama**: `/api/tags` elenca anche modelli remoti (`remote_model`, `remote_host`). *Stays on this
    computer* riconosce solo i nomi `:cloud`/`-cloud`: un modello remoto con un altro nome conterebbe come
    locale e salterebbe il controllo dei segreti. Va letto `remote_host` (dalla lista, o da `/api/show`)
    prima di dire "resta su questo computer".
  - **Codex**: la lista viene da `codex debug models`, che è sotto `debug` e può cambiare forma senza
    avviso. Se cambia, la lista dà l'errore "in a form CtrlGit does not read" e resta il campo libero.
  - **Copilot**: nessun comando non interattivo elenca i modelli (solo il testo di `copilot help config`),
    quindi resta il campo libero (decisione di Matteo, 14/12/2026). Se la CLI ne aggiunge uno, si usa.
- [ ] **Anteprima Markdown** (piano UI del 17/11/2026): un file di diversi MB compare dopo circa
  430 ms (5 MB, letto in background): mostrare subito l'inizio e colorare i blocchi di codice solo
  quando entrano in vista; `Ctrl+A` nell'anteprima; la voce in
  Compare; le immagini remote a richiesta (oggi mai scaricate). Solo se servono davvero.
- [ ] **Mermaid** (piano UI del 17/11/2026): i tipi oltre i 10 inclusi (mindmap, C4, sankey…)
  restano codice. Fatto: provarli in merman, misurare quanto cresce il binario release (merman pesa
  già circa 25 MB) e decidere con Matteo.
- [ ] **Icone dei file** (piano UI del 17/11/2026): il salto a un file in Compare era passato da
  4,2–4,6 a 4,7 ms contro `152ea0f`, forse rumore. Fatto: `bench_compare_navigation` con
  `ctrlgit.ui.materialFileIcons` acceso e spento, stesso binario; chiusa se la differenza è rumore.

Esclusi per scelta (15/11/2026, Matteo): **comandi personalizzati** (i task di Client K
vorrebbero l'ambiente di Client K, un'altra dipendenza esterna per poco guadagno); **più
repository insieme** (poco utile, e una vista sempre aggiornata vorrebbe fetch continui e
pesanti); **`git notes` e `git subtree`**. Prima ancora: git-flow, discussione e review delle PR dentro l'app, project management
(Jira, Kanban), funzioni cloud a pagamento (cloud patches, team view di Client A).

## 2. Verifiche dal vivo

Quello che i test automatici non vedono e che non si è potuto provare: servono account, token o
sistemi che mancavano. I passi dettagliati sono in
[`reviews/VERIFICHE_MANUALI.md`](reviews/VERIFICHE_MANUALI.md).

Raccolte per sistema; l'ordine della sessione Windows, passo per passo, è nella sezione 6 di
[`reviews/PULIZIA_ROADMAP_2026-12-05.md`](reviews/PULIZIA_ROADMAP_2026-12-05.md).

### Windows

- [ ] **Rebase con i file non tracciati messi da parte: Windows e macOS dopo l'ultima tornata**
  (`f08603bd`, 04/12/2026). **Da riprovare su HEAD**: il rebase che mette da parte è cambiato dopo queste
  prove (`c388d01d` in `set_aside.rs`; `be154f88` e `a22b61c1` nel rebase e nei suoi test,
  05/12/2026). Su Windows, prima delle correzioni finali
  (`60f6dc5`), sono passati i test core (13/13) e UI (3/3), i rename che cambiano solo le maiuscole,
  un file in sola lettura e
  20 000 file (git 17,0 s, che li cancella; CtrlGit 39,3 s, che li tiene; Defender spento). Dopo
  l'ultima tornata (`e0b92a8`, 04/12/2026): core 28/28 (due test saltati, file system senza
  maiuscole), UI 4/4; rimozione (con e senza `--force`) e prune di un worktree che tiene file messi
  da parte rifiutati in 8 combinazioni (percorsi assoluti e `worktree.useRelativePaths`, con `\` o
  con `/` e lettera di unità minuscola), e a rebase finito i file tornano e la rimozione riesce;
  20 000 file di nuovo con Defender spento (git 16,6–16,9 s, CtrlGit 39,2–39,5 s). Un file aperto
  senza condivisione della cancellazione veniva perso: lasciato dov'era, git si fermava su A e un
  *Continue* (o *Retry* di *File in Use*), chiuso il programma, lo sovrascriveva e lo cancellava;
  ora il rebase non parte e dice quale file chiudere (`0af20d6`, contro-revisione corretta in
  `2a82a3d`, unite in `9c892ab` il 04/12/2026). La contro-revisione di `2a82a3d` (05/12/2026) ha
  portato un marcatore privato per ciò che si lascia a git (un `Unsupported` del sistema, su FUSE
  o CIFS, faceva passare un file in silenzio) e la copia tra file system con `create_new` (due nomi
  diversi solo per le maiuscole, con la Git directory che non le distingue, si sovrascrivevano: il
  secondo ora rifiuta il rebase). Nella finestra vera su Windows (UHD 630, DirectX
  12, con `scripts/windows-real-window.ps1`) la barra di stato mostra *Rebase failed: Nothing was
  rebased: 'gen/f2' is in the rebase's way…*, il ramo e il file intatti. Restano:
  - Windows, con Defender acceso: gli stessi 20 000 file (sulla macchina di prova una policy,
    `HKLM\SOFTWARE\Policies\Microsoft\Windows Defender\Real-Time Protection`, lo tiene spento);
  - Windows, nella finestra vera: la nota nel dialogo *Remove Worktree*;
  - macOS: nomi scritti in NFC nei commit e in NFD su disco (o il contrario) con
    `core.precomposeUnicode`: il confronto dei nomi è esatto, quindi un file potrebbe non essere
    riconosciuto e non essere messo da parte; git allora si ferma, o cancella il file se è ignorato
    (il caso principale: `build/`, `node_modules/`); il `TMPDIR` dietro un symlink nel confronto dei
    percorsi dei worktree.
- [ ] **Windows con l'antivirus aziendale** (unione del 05/12/2026: una sessione sulla macchina
  aziendale, con tutte le misure qui sotto, gli stessi bench prima sul PC con Defender):
  - review 2026-11-18, W6, W12: scrivere un comando nel campo dell'editor di *Settings → External
    Tools* non ferma la UI (ricerca su un thread), e
    riaprire *Settings* rifà le sonde; refresh completo e status su un repository grande con un file
    aperto nell'editor, tempi contro `a5881d7` (`first_page_kept` della fase 8, un controllo del
    file su disco per refresh della fase 4). Sul PC di sviluppo, senza quell'antivirus, la UI non si
    ferma. Anche le righe di comando lunghe e i costi per processo della review 2026-11-25 (M25,
    sezione 11), ragionati e non misurati lì.
  - dalla voce della ristrutturazione e delle review 2026-12-01/01b: il costo della sonda del `.git`
    prima di ogni processo git e della camminata su disco all'avvio (prima un benchmark apposta, S su
    Linux); la domanda dei discard misurata con Defender, 0,25–1,5 s (Linux 20–70 ms; verifica, 6);
  - *Undo Stash Apply* misurato con l'antivirus (le letture dei file; fase 4 del piano dopo la review
    2026-11-25);
  - il costo dei processi git in più di *Discard all* e della visita dei repository rotti (review
    2026-11-26, B2, e il modulo della fase 2): misurato il 27/11/2026 su Windows 11 a `97d3a49`
    (`bench_discard`, 20 000 file, Cestino sostitutivo sullo stesso disco): 25,5 s e 10 processi git
    (Linux circa 4,2 s), di cui `checkout -- .` 8,4 s, le 20 001 rinomine 6,4 s, `git diff` 2,0 s e
    circa 7–8 s di letture del disco di CtrlGit tra un comando e l'altro; di nuovo il 02/12/2026 a
    `63410c4`: 26,9–28,1 s, `checkout -- .` 10,1 s, `git diff` 2,4 s, 13,3 s fuori da git
    ([verifica](reviews/VERIFICA_WINDOWS_2026-12-02.md), 6). Ridurre i 13 s fuori da git è lavoro
    di prestazioni da fare dopo la misura;
  - la tabella di `REVISIONE_VISTA_GIT_2026-11-20.md` sezione 6.3, per la voce dello stato in
    processo in *Alta priorità*.
- [ ] **Windows e macOS: la ristrutturazione e le review 2026-12-01 e 2026-12-01b** (sezione 11
  delle review [2026-12-01](reviews/CODE_REVIEW_2026-12-01.md) e
  [2026-12-01b](reviews/CODE_REVIEW_2026-12-01b.md) e *Da provare su Windows* del
  [piano](reviews/PIANO_RISTRUTTURAZIONE_PASSI_2_4.md)). Windows fatto il 02/12/2026
  ([verifica](reviews/VERIFICA_WINDOWS_2026-12-02.md): suite, fiducia, generatore, apertura con le
  forme dei percorsi, named pipe come `include.path`, discard e restore dei sottomoduli e dei file
  marcati); il resto di Windows il 15/12/2026 nelle [prove della fase 8 della 0.33](reviews/PROVE_WINDOWS_0.33.md)
  (sezioni 3, 4 e 9: il kill del lanciatore dopo 10 s con un `include.path` su una condivisione UNC che non risponde,
  il conteggio dei repository tenuti, *Combine* a 1920 px, il restore di più file a Cestino acceso e spento,
  l'annullamento di un job dei sottomoduli); resta:
  - macOS: tutto (il generatore con 50 casi, `core.ignoreCase`, l'ordine di `Tab` nelle intestazioni
    con le scorciatoie di macOS).
- [ ] **Windows, passata della review 2026-11-25** (i passi in
  `reviews/CODE_REVIEW_2026-11-25.md`, sezione 13): fatta il 26/11/2026 su Windows 11 via SSH (W1,
  W2, W3 per il push e *Discard all*, W5 headless con `ctrlgit.exe` vero come `GIT_ASK_YESNO`, W6,
  W8; corretti `contained` con maiuscole, nomi 8.3, `subst` e percorsi con `:`, e i comandi oltre
  la riga di comando del controllo prima del push; W4 e W5 il 02/12/2026, nella
  [verifica](reviews/VERIFICA_WINDOWS_2026-12-02.md); *Stage all* con 600 sottomoduli nascosti, il pannello e i
  menu dei sottomoduli e dei repository annidati il 15/12/2026, nelle
  [prove della fase 8 della 0.33](reviews/PROVE_WINDOWS_0.33.md), sezione 4). Resta W7: un clic del tasto indietro
  di un mouse vero fa un passo solo, a mano su un desktop vero (il desk agent inietta solo tastiera e tasti
  sinistro e destro). *Undo
  Stash Apply* con l'antivirus è nella voce dell'antivirus (la passata ha aggiunto solo test di
  correttezza con giunzioni e link).
- [ ] **Windows e macOS, le correzioni della review 2026-11-26** (sezione 11; il costo di *Discard
  all* con l'antivirus è nella voce dell'antivirus): le esclusioni passate su standard input fatte su Windows il
  15/12/2026 (*Stage all* con 600 sottomoduli, [prove della fase 8 della 0.33](reviews/PROVE_WINDOWS_0.33.md),
  sezione 4); resta una cartella del percorso scambiata con un link tra il controllo e l'apertura (fase 6: su Windows
  il link è ancora
  seguito); su macOS il confronto dei nomi dei link senza maiuscole e in NFC (B16, provato solo con
  i test e clippy). Sospetti della contro-revisione della fase 6, non verificati: kernel overlayfs
  4.12–4.18 (dev e inode diversi, file rifiutati), lease NFS e Samba con `O_NONBLOCK`.
- [ ] **Prova dal vivo su Windows e macOS delle sette fasi del piano UI del 17/11/2026**
  ([`PIANO_UI_2026-11-17.md`](reviews/PIANO_UI_2026-11-17.md)): lì sono passati solo clippy e i test
  di Linux. Fatte il 02/12/2026 le icone e la prima schermata al 125% e al 150%
  ([verifica](reviews/VERIFICA_WINDOWS_2026-12-02.md), 4.2), il 15/12/2026 l'edit mode al 125% e al 150% (Ctrl+F,
  scroll, matita nel diff; [prove della fase 8 della 0.33](reviews/PROVE_WINDOWS_0.33.md), sezione 6). Restano su
  Windows *Open in Diff Tool* con il merge tool esterno (gli strumenti esterni con l'antivirus sono nella voce
  dell'antivirus); su macOS tutto.
- [ ] **Force push dopo una riscrittura, la seconda fase su Windows** (bottone *Force Push ↑N*,
  *Integrate and Replace* con e senza conflitto, amend con *Commit and Push*; nella finestra vera su
  Linux provata il 24/11/2026). Anche su un ramo con il nome di un tag (`f41b1e4b`, 05/12/2026).
- [ ] **Windows, *Stop for This Repository*** della manutenzione in background (review
  2026-11-16, W15): con l'Utilità di pianificazione, `maintenance.auto` tolto e l'attività di
  quel repository non più eseguita. Registra attività di sistema: chiedere a Matteo prima.
- [ ] **Windows, scala dello schermo al 125% e al 150%** (review 2026-11-18, W14, W15): icone di
  file e cartelle nitide e allineate, l'avvio e la prima schermata provati il 02/12/2026
  ([verifica](reviews/VERIFICA_WINDOWS_2026-12-02.md), 4.2); l'anteprima nitida dopo un passo di zoom il 15/12/2026
  ([prove della fase 8 della 0.33](reviews/PROVE_WINDOWS_0.33.md), sezione 6). Resta *Create Pull Request* alla
  finestra minima con un rifiuto lungo del server (M28): serve un server che rifiuti, cioè un account vero o un remote
  di rete, che il desk agent non usa per scelta.
- [ ] **Windows, `Esc` in un dialogo modale sopra *Settings*** nella finestra vera (review
  2026-11-18, W15, M37): chiude solo il dialogo. Il test e2e passa su Windows. Si prova senza toccare il
  portachiavi con *Create Branch* aperto dalla palette sopra *Settings*, come fa
  `adv_esc_in_a_dialog_over_settings_leaves_settings_open`; i dialoghi sono passati da
  `open_dialog.rs` (`c8131794`, 05/12/2026): da provare su HEAD.
- [ ] **Windows, Gestione credenziali** (review 2026-11-18, W16): il 15/12/2026 un token finto salvato nel
  Credential Manager, riletto da un processo nuovo, *Test Connection* che dice il 401 e *Clear Token* che lo toglie
  ([prove della fase 8 della 0.33](reviews/PROVE_WINDOWS_0.33.md), sezione 7). Resta: *Create Pull Request* e la
  sezione PULL REQUESTS rispondono, anche con il portachiavi lento o bloccato. Serve un account
  di prova e un portachiavi che non risponde, o prima la voce *Portachiavi nelle prove dell'app* (sezione 4).
- [ ] **Windows, `diff.guitool` con `--gui`** su WinMerge o Beyond Compare (review 2026-11-18,
  W7): gli argomenti sono coperti dai test, gli strumenti non erano installati.
- [ ] **Windows, `Shift` + rotella** su una tabella larga dell'anteprima, con un mouse vero
  (review 2026-11-18, W14, M16): con lo `Shift` iniettato da computer-use non si muoveva nulla;
  la rotella orizzontale fa scorrere la tabella.
- [ ] **Windows, trascinare una cartella da Explorer con un dialogo aperto** (review 2026-11-16,
  W7): niente cambio di repository, un messaggio nella barra di stato. Il computer-use ha
  Explorer senza trascinamento: va provato a mano.
- [ ] **Casi non provati della review 2026-11-25** (sezioni 6 e 11): le varianti
  dell'animazione d'avvio una per una (ora cinque, `splash/variants.rs`; si vedono su Linux) (due
  viste: non nella fase 7 del piano dopo la review); un
  SVG che dichiara un'altezza enorme su una GPU vera in release (M16, ora limitato da
  `bounded_size`: serve una GPU vera). Gli altri sono stati provati nella fase 7 del piano dopo la
  review (26/11/2026). Le CLI e i servizi veri sono nella sezione *Account e servizi veri* qui
  sotto. Su macOS nulla di
  quella review è stato provato a run time (solo clippy): vale la sezione *macOS* qui sotto.

- [ ] **Windows 10**: con *Local SSH agent* e *Ask*, un host mai visto apre il dialogo
  (correzione con `DISPLAY=:0` per l'ssh 8.1 di Windows 10, provata solo su Windows 11). Con
  l'OpenSSH 8.1 anche: un prompt del server che nomina `~/.ssh/…` non riceve la passphrase
  ricordata (review 2026-11-16, W4, M2). Non provato dal vivo: nessuna macchina Windows 10. Il 15/12/2026
  Matteo ha deciso di tenere Windows 10 come minimo supportato senza questa prova (piano 0.33, fase 8).

### macOS

- [ ] **macOS** (CtrlGit.app aperta dal Dock): trova git-lfs e `node` di Homebrew per gli hook;
  `echo $LANG` nel terminale integrato non è vuoto; selettore di cartelle, portachiavi,
  scorciatoie con `Cmd`.
- [ ] **macOS, *Discard* nel Cestino** (review 2026-11-16, W19, M16): nessun dialogo
  Automazione, anche con migliaia di file.
- [ ] **macOS, cartelle sull'icona del Dock e *Apri con*** (filone D, voce 5): con
  `CFBundleDocumentTypes` per `public.folder` (ruolo Viewer, rango Alternate) CtrlGit deve
  comparire per le cartelle senza diventare l'app predefinita del Finder. Da provare su un Mac
  vero: che compaia, e cosa succede all'apertura. winit 0.30 non passa l'Apple Event che nomina la
  cartella (servirebbe un `NSApplicationDelegate` con `application:openURLs:`), quindi l'app si
  apre senza; AppKit potrebbe anche mostrare "impossibile aprire documenti di questo tipo". Poi, come
  codice da scrivere su un Mac (winit 0.30.13 non lo fa): aprirla davvero (delegate,
  `application:openURLs:`) e il *Servizio del Finder* (`NSServices`).

### Account e servizi veri

- [ ] **Test Connection con un token valido su Azure DevOps** (`_apis/connectionData` senza
  versione), anche su un Azure DevOps Server. (GitHub e GitLab.com provati il 15/12/2026, fase 7
  della 0.33: [`ACCOUNT_VERI_0.33.md`](reviews/ACCOUNT_VERI_0.33.md).)
- [ ] **PR di progetti privati su Azure DevOps**: elenco, filtri, checkout. (GitLab.com provato il
  15/12/2026 dalla REST: elenco, filtri, checkout di `refs/merge-requests/<n>/head`.)
- [ ] **CLI `glab` e `az`** autenticati: stesso elenco e stesso checkout delle API REST. Il
  15/12/2026 GitLab.com è passato solo dalla REST (`glab` non installato sul nodo Linux).
  **Fatto quando** con `glab` autenticato l'elenco, i filtri e il checkout di una MR danno quello
  che dà la REST, e lo stesso con `az` su Azure DevOps.
- [ ] **Servizi mai provati con un account reale**: Bitbucket.org, Bitbucket Data Center, Azure
  DevOps e Azure DevOps Server, GitHub Enterprise, GitLab Self-Managed (solo server finti).
  Per Azure: creazione con `project.id`, chiavi SSH solo RSA.
- [ ] **PR e CI di Bitbucket, creazione delle PR** (piano Bitbucket, PR e repository enormi): con
  account veri sui 5 servizi la creazione di una PR, la bozza, una PR già aperta, un fork (la
  creazione è provata da Matteo su Linux, il 16/11/2026, su GitHub e GitLab, e di nuovo il
  15/12/2026 nella fase 7 della 0.33 con la bozza e la PR già aperta: restano Bitbucket,
  Azure DevOps e i casi *Publish and Create* da `origin/main` e *Cancel* durante il push); su
  Bitbucket Cloud che il consumer OAuth di Git Credential Manager abbia `pullrequest` in lettura e
  scrittura e legga gli statuses, che `/commit/{hash}/statuses` accetti l'hash di 12 caratteri, cosa
  risponde un secondo POST con gli stessi branch; su Data Center il ripiego di
  `/rest/build-status/1.0` e `draft` prima della 8.18; i testi d'errore di GitLab, Data Center e
  Azure presi dalla documentazione.
- [ ] **GitHub con organizzazioni**: il token di Git Credential Manager (`repo gist workflow`,
  senza `read:org`) potrebbe non vederle tutte. Non provate il 15/12/2026 (fase 7 della 0.33):
  l'account di Matteo non ha organizzazioni e Matteo ha scelto di non crearne una. **Fatto
  quando** con un account membro di un'organizzazione il clone dalla lista mostra i suoi
  repository (anche con il token di Git Credential Manager), e PR, checkout e CI di un repository
  dell'organizzazione funzionano come su uno personale.
- [ ] **La data nel dialogo delle pull request** (fase 7 della 0.33): *Browse & Check Out Pull
  Requests…* scrive `updated 2026-12-15T12:42:26Z` (su GitLab con i millesimi), com'è nella
  risposta del servizio. **Fatto quando** la data è scritta come nel resto dell'app (relativa o
  nel formato delle Impostazioni), con un test.
- [ ] **La PR già aperta detta prima di inviare** (fase 7 della 0.33): la finestra *Create Pull
  Request* lo sa dalla lista caricata, ma lo dice solo la risposta del server (*… was already
  open: #5*). **Fatto quando** con una PR aperta per lo stesso branch e la stessa destinazione la
  finestra la nomina, con il suo link, prima di **Create**, e il pulsante principale la apre; con
  un test.
- [ ] **`gh` installato e non autenticato su un host** (review 2026-11-18, M29): l'intestazione
  delle pull request suggerisce `gh auth login` solo senza token e con un 401/403, e mostra
  l'errore REST da solo altrimenti; lo stesso con `glab` vero. (Il 404 senza token, che salta il
  suggerimento, è in *Alta priorità*.)

### Linux

- [ ] **Linux, *Apri con → CtrlGit*** (filone D, voce 5): `MimeType=inode/directory` nel
  `.desktop`; da provare su omarchy e su un GNOME che CtrlGit compaia e che i file manager restino
  i predefiniti per le cartelle.

## 3. Limiti noti

Accettati durante le revisioni, con il motivo. Si riaprono se diventano un problema reale.

- **Su Windows un'operazione annullata mentre parte la shell di Git può far fallire quella che le sta accanto** (31/12/2026,
  difetto di Git per Windows, visto nei test e riprodotto): se un `sh.exe` viene chiuso nei primi istanti e un altro sta
  partendo, la memoria che condividono resta fatta a metà. L'altro aspetta 15 secondi e finisce con `fatal error - add_item
  … errno 1`, e così i seguenti, finché ce n'è uno aperto. Nell'app servono due operazioni con hook o editor insieme, e
  passa da sé; nei test, che annullano di proposito, ne ha fatti cadere 49 su GitHub e 194 sul nodo Windows. I test ora
  tengono aperta una shell (`tests/common/held_shell.rs`): 0 volte su 1 601, contro 3 su 9 senza. Si riapre se un utente
  lo vede: l'app potrebbe tenerne aperta una mentre un'operazione è in corso.

- **Su Windows un file aperto dopo il controllo, o un `.exe` del repository in esecuzione, può ancora fermare a metà
  un Hard Reset o un discard** (fase 1c della 0.34, decisione D-E, 16/12/2026): CtrlGit prova ogni file che il
  Cestino o git toccheranno subito prima (un'apertura per file, circa 34 µs l'uno sul nodo Windows) e rifiuta,
  nominandolo, un file tenuto aperto senza condivisione della cancellazione. Un programma che lo apre fra il
  controllo e il comando non si vede, e un programma in esecuzione si lascia aprire ma non cancellare. Allora il
  messaggio dice che cosa ha preso il Cestino e che cosa git non ha finito, come prima. Scritto nella guida e nella
  scheda `reset.hard`.

- **Il checkout, anche dopo l'autostash, scrive sopra un file ignorato dove il ramo ha un file** (classe 3 del
  generatore, decisa da Matteo il 05/12/2026, scritta nella guida dalla fase 1c della 0.34): fa quello che fa git,
  e `git stash --include-untracked` non salva i file ignorati. Il filtro
  `checkout-writes-over-an-ignored-file-the-target-has` resta in `KNOWN` come documentazione.

- **Uno stash di molti file scelti non si fa: su Windows da circa 260 file con percorsi di 100
  caratteri, su Linux da circa 12 000, su macOS da circa 6 000** (fase 4 della 0.31, trovato dalla suite del nodo
  Windows; esteso a ogni sistema nella fase 5b, minori 1 e 2 della revisione mirata): CtrlGit passa i
  percorsi a `git stash push` sullo standard input, ma git li ripassa sulla riga di comando ai
  processi che lancia (`git add`, `git diff-index`, `git checkout`: `add_pathspecs` in
  `builtin/stash.c`, ognuno come `:(literal,prefix:0)<percorso>`), che oltre i 32 767 caratteri su
  Windows e oltre `ARG_MAX` altrove non partono; git salvava lo stash e poi non ripuliva i file.
  CtrlGit lo dice prima e non fa nulla (*Stash all*, o meno file per volta; `stash_paths_fit`). Si supera solo costruendo lo stash senza `git stash` (un indice
  temporaneo e `git stash store`), da valutare se qualcuno ne ha bisogno.

- **Un `exec` fallito in un rebase avviato dal terminale non apre la vista** (domanda D6 della revisione
  mirata della 0.32, decisa da Matteo il 14/12/2026: resta, scritta): git non lascia `stopped-sha`,
  `REBASE_HEAD` né `amend`, gli stessi file di un `exec` ancora in corso; aprire la vista lì toglierebbe la
  finestra a ogni passo a chi lavora nel terminale. La barra sopra il grafo dice comunque che il rebase è in
  corso. Scritto nella scheda `operation.panel`.

- **Con la Git 2.39, dopo un `git rebase --continue` rifiutato nel terminale, CtrlGit lascia il passo a git**
  (minore 29 della revisione mirata della 0.32, scritto nella scheda `operation` dalla fase 8b della 0.32, chiuso
  come limite nella fase 5 della 0.33): quella git conta il passo due volte in `end` e tiene `stopped-sha`, quindi
  il passo rimesso nel todo non si riconosce. Una correzione messa in stage su un file che il passo aggiunge la
  committa git, che poi ripesca il commit e si ferma sul suo conflitto con la correzione; *Skip* ripesca il passo,
  come `git rebase --skip`. Solo con la 2.39 (Debian 12, macOS) e solo dopo un `--continue` del terminale
  rifiutato; da *Continue* di CtrlGit il passo si riconosce con ogni git. Distinguerlo vorrebbe indovinare da
  `end` quale delle due righe è il passo, con il rischio di saltarne uno vero.

- **Uno stash applicato dal terminale e fermo in conflitto chiama B *Incoming (theirs)***: CtrlGit sa quale
  stash ha applicato solo quando lo applica lui (`stash_applied_with`); git non scrive da nessuna parte quale
  stash `git stash apply` stava applicando. Si toglierebbe solo indovinando dallo `stash@{0}`, che può essere
  un altro (fase 3 della 0.33).

- **Una scheda lasciata su conflitti senza operazione (uno stash applicato) li ritrova come "la stessa
  fermata"** anche se nel frattempo, da un terminale, sono stati risolti e ne è nato un altro con un nuovo
  `git stash pop` (contro-revisione della fase 3 della 0.33): senza operazione la chiave della fermata è
  solo il repository, e nessuna lettura senza conflitti è passata mentre la scheda era nascosta. Lo strumento
  resta chiuso se lo era; i nuovi conflitti sono comunque nella barra e nel pannello. Distinguerli vorrebbe
  sapere quale stash git sta applicando, che git non scrive.

- **Un passaggio "solo logica" di eframe può far scalare due volte la rotella** (revisione mirata
  della 0.31, minore 4; la correzione è nella voce dello scorrimento in *Media priorità*): quando un
  `RedrawRequested` è in ritardo di 250 ms o la finestra è nascosta, eframe 0.37 fa un passaggio
  `PassMode::LogicOnly` in cui `raw_input_hook` scala gli eventi della rotella senza che egui li
  consumi, e al frame dopo li scala di nuovo: uno scatto scorre circa il doppio o il triplo. Raro, e
  si vede solo come uno scorrimento più lungo; letto nel codice di eframe, non visto dal vivo.

- **Un SVG costruito apposta può ancora chiudere l'app** (contro-revisione del 22/11/2026):
  usvg e resvg ricorrono senza limite sulle catene di riferimenti (`clip-path`, `mask`, pattern,
  `fill` ereditato). Lo stack da 256 MiB (`SVG_STACK`, solo spazio di indirizzi) regge 100 000
  `clipPath` in catena a 10 × 10 px, ma un file fatto per andare oltre lo sfonda; e ogni clip o
  mask della catena tiene un layer grande quanto il disegno, quindi una catena corta su un SVG
  4096 × 4096 esaurisce la memoria (c'era anche prima). Un controllo che replicasse la semantica
  di usvg è stato provato e scartato: aggirabile in sei modi e con falsi rifiuti. La soluzione
  vera è disegnare gli SVG del repository in un processo figlio, con limiti di memoria e di tempo
  (crash isolato, ~1 avvio di processo per SVG). Ricontrollata dalla review 2026-11-25 (sezione 4):
  ancora aperta; il limite delle dimensioni di M16 non la tocca, e l'espansione di `<use>` è
  limitata da usvg 0.50 (1 000 000 di nodi).
- **Nomi di file non UTF-8**: i path sono stringhe UTF-8 in tutto il core. Il file si vede con
  `�` e le azioni sul singolo file danno un messaggio; *Stage All* lo prende. Un repository
  annidato con un nome non UTF-8 non è escluso da *Export Working Changes as Patch* (review
  2026-11-25, fase 6).
- **Fiducia e config condivisa** (review 2026-11-25, fase 1): gli `includeIf "onbranch:…"` e
  `gitdir:` del config comune sono coperti dalla fiducia data al repository anche quando la domanda
  non li elencava (un altro worktree o branch: la direttiva sta nel file fidato); per un repository
  annidato un hook da config conta qualunque sia il suo evento (prudente, a differenza dei file di
  hook).
- **Undo di un drop e rami senza reflog** (review 2026-11-25, B2): un ramo impilato con
  `core.logAllRefUpdates=false` non torna con l'Undo; la guida lo dice.
- **Errori riconosciuti dal testo**: separare `set_error` da `set_status` toccherebbe circa 300
  chiamate.
- **Editor del rebase rifiutato**: il piano modificato non si tiene, l'editor si riapre sui
  commit di adesso.
- **Costi per frame della sidebar e dell'albero dei file**: con 9.399 ref la sidebar visita
  ancora tutte le righe aperte (1,8 ms); con 50.001 file l'albero confronta la lista a ogni
  frame (0,7 ms). La versione completa tocca sezioni, cartelle e drag and drop.
- **Letture al clic sul thread UI**: `file_at_revision`, `commit_message`, i piani di cherry-pick e
  rebase, il reflog, `reword_impact` e il controllo di fiducia girano su un thread
  (`app/click_reads.rs`, da `71fecc86` dell'08/11/2026 e `aedb684d` del 13/11/2026); le sonde del file
  system della fiducia all'apertura di un repository (`trust_key`, `check_key`: nessun processo git)
  restano sul thread della finestra, con le altre della voce *Letture piccole rimaste sul thread della
  finestra* qui sopra (M3, chiusa il 19/12/2026, ha portato su un thread il resto).
- **Annulla su Windows**: forzato (`taskkill /F`), può lasciare un lock che l'app poi propone di
  togliere.
- **Diff per righe**: CtrlGit usa l'algoritmo di git (`diff.algorithm`), non quello di Client K.
- **Link a cartelle su Windows** senza modalità sviluppatore: non vengono copiati, il messaggio
  lo dice (la libreria standard di Rust non crea i junction).
- **macOS, hook**: il PATH prende le cartelle di sistema e di Homebrew, non quelle di nvm, mise,
  asdf o `~/.local/bin`.
- **Rebase con i file non tracciati messi da parte** (`f08603bd`, 04/12/2026, tre contro-revisioni).
  Dove un file ignorato non viene messo da parte, git fa ciò che faceva da solo: lo sovrascrive e
  lo cancella senza dirlo (un nome non riconosciuto, i merge qui sotto; su Windows un link
  simbolico in un worktree su un altro volume, che non si ricrea senza il diritto di farlo). Un
  file che non si riesce a spostare (aperto da un altro programma su Windows, una cartella in sola
  lettura) ferma il rebase prima che parta; su Unix un link simbolico tra file system diversi è
  ricreato con la stessa destinazione (verificato con un test unitario, non con due volumi veri).
  - Non vale per un pull con rebase (la guida lo dice).
  - I merge riapplicati con `rebase.rebaseMerges` (solo da config: CtrlGit non passa
    `--rebase-merges`, e l'editor interattivo non ha righe di merge) non sono letti
    (`rev-list --no-merges`): un percorso che solo un merge cancella non è messo da parte; uno
    cancellato da un commit e riaggiunto da un merge sì, e il restore tiene la copia dell'utente
    (*the branch tracks their path now*) invece di lasciare a git il rifiuto.
  - La protezione dei worktree vale solo dentro CtrlGit: un `git worktree remove` o
    `git worktree prune` da terminale o da un altro client, e il prune automatico di `git gc`
    (`gc.worktreePruneExpire`, tre mesi di default), cancellano `.git/worktrees/<id>/ctrlgit-set-aside`
    con le copie tenute; la guida dice solo di `git gc`. Il controllo del prune considera sparita
    la cartella con `symlink_metadata`: un `.git` che è un link rotto git lo pota, il controllo no.
  - Il lock è un mutex del processo, preso dalla rimozione ma non dal prune: due istanze di
    CtrlGit sullo stesso repository non si escludono, e resta una finestra stretta in cui un rebase
    avviato in un worktree spostato a mano mentre il prune gira mette da parte file in una cartella
    che il prune cancella.
  - La rimozione di un worktree, anche con `--force`, è rifiutata finché nella sua cartella Git ci
    sono file messi da parte: un rebase fermo lì (git la farebbe) o copie tenute da un restore. Si
    finisce o si annulla il rebase lì, o si spostano i file fuori da quella cartella. Il rifiuto
    dice dove sono, non che cosa il restore ha tenuto e perché.
  - Con due cartelle `.git/worktrees/<id>` che nominano lo stesso worktree, sparito dal disco, la
    rimozione guarda la prima nell'ordine del file system: git può cancellare l'altra senza che i
    suoi file messi da parte siano stati controllati (il prune le guarda tutte).
  - Una copia tenuta (`kept`) non viene ritentata da sola: resta nominata finché l'utente la sposta.
  - Il rifiuto per un file che non si sposta dà l'errore del sistema così com'è: quando l'errore è
    nella cartella della Git directory (disco pieno, cartella non creabile) non dice da quale lato
    rimediare. Il messaggio di ciò che un restore tiene (`Kept::message`) elenca i nomi senza "and"
    prima dell'ultimo.
- **Lista dei worktree che non si legge** (`7874384`, 04/12/2026, contro-revisione 05/12/2026): la
  corsa con un unlock è letta una seconda volta, e Undo/Redo di un drop non usano più la lista
  (`%(worktreepath)`). Quando la lettura fallisce per sempre (un `locked` illeggibile, una cartella
  di amministrazione rotta) la barra laterale dice *Can't read the worktree list*, con l'errore di
  git nel tooltip, invece di "(No worktrees)", e la palette lo dà come ragione per *Remove
  Worktree* (05/12/2026). Resta: finché la lista non si legge, *Add Worktree* non avvisa di un ramo
  già estratto in un altro worktree (lo rifiuta git) e, aperto da un worktree collegato, propone la
  cartella accanto a quello invece che accanto al principale; il grafo non mostra i badge dei
  worktree.
- **Force push dalla toolbar e un `pushRemote` diverso** (review 2026-11-25, sezione 4): il bottone
  della toolbar non segue un `pushRemote` diverso dall'upstream (fork) né un refspec di push: lì
  resta *Push* e il rifiuto si spiega come prima. Per scelta e senza rischio; la conferma di *Force
  Push…* nel fork è corretta a parte (M3).
- **Force push e un merge annullato con un reset** (24/11/2026): resta in *Push Rejected*. La
  contro-revisione ha mostrato che "i suoi commit sono ancora su un altro ramo remoto" non basta: un
  `git pull` con merge mette nello stesso posto i commit pushati su questo stesso ramo, e il ramo
  remoto può essere stato cancellato sul server. (Le due fasi del force push sono fatte: dialogo
  `Replace the Remote Branch`, *Push Rejected* con i commit e gli autori, *Force Push ↑N*, *Integrate
  and Replace*, *Commit and Push* dopo l'amend; i 16 scenari validati da Matteo sono nell'artifact
  "Force push in CtrlGit".)
- **Il menu di un repository annidato non fidato** (i suoi comandi girerebbero a una lettura)
  mostra *Add as Submodule…* e *Stage as Embedded Repository…* grigi solo dopo la lettura del suo
  pannello (il clic destro la avvia); il clic prima della risposta rifiuta comunque con il motivo.
  La fase 5 del piano dopo la review (26/11/2026) ha tolto il caso "senza commit" (dal refresh,
  scelta di Matteo); la fiducia resta dalla lettura del pannello: leggerla al refresh vorrebbe un
  `git config --list` per annidato.
- **`read_submodules` senza cache** (contro-revisione del 24/11/2026 sui sottomoduli, ricontrollato
  dalla review 2026-11-25, sezione 4): rilegge il `.git` e la `config` di ogni submodulo
  inizializzato e fa un `stat` di `.gitmodules` per ciascuno, ma solo quando cambia il digest dei
  sottomoduli: una cache per data e dimensione del file. Lasciato dalla fase 5 del piano dopo la
  review (punto opzionale, 26/11/2026): nessun percorso per frame, costo solo a digest cambiato.
  Con la fase 7 del piano 0.34 (19/12/2026) i sottomoduli si leggono su al più 8 thread e senza processi git.
- **Una finestra alta 1,6 milioni di px**: dopo un `MoveWindow` con
  quell'altezza (per errore in una prova) la finestra non disegna più, anche ridimensionata, e il
  processo risponde (review 2026-11-18, fase
  12). Nessun panic: il limite della superficie di A10 regge. Non riprodotto con dimensioni
  realistiche.
- **Costi per frame accettati** (review 2026-11-18, sezione 9; review 2026-11-25, M29): l'`interact`
  delle diff incorporate in Compare costa 0,03–0,05 ms a frame (da guardare solo se Compare
  cresce); il frame vuoto costa 3–4 µs più di `9cf1b61`, quasi tutti dello zoom nella barra di
  stato (+7,5 µs, spostato lì da `0911f61`): toglierlo sarebbe un cambiamento visibile.

## 4. Test e infrastruttura

- [x] **CI e release di nuovo su GitHub Actions** (16/12/2026: il repository è pubblico, e su un repository pubblico i
  runner standard sono gratuiti). **La parte della CI è fatta** (fase 1d del piano 0.34, 16/12/2026): il blocco per la
  fatturazione non vale più, *CI and Release* fa girare i test sui tre sistemi e il lint su Linux, e i 16 test rossi
  del primo run (`49901199056`) sono corretti (da confermare col run sul ramo della fase); `AGENTS.md`, la skill `verify`, `code-rules.md` e `platform.md` dicono che la CI
  gira. **Restava la release** (fatta con la 0.35.0, in fondo a questa voce): la skill `release` (sezione *Release without Actions*), la decisione D18 e
  `testing.md` (i controlli dei pacchetti) dicono ancora la release locale, e mancano gli installer macOS. **Fatto
  quando** una release esce da Actions con i pacchetti dei tre sistemi (la prossima release). **S**.
  **Prova del 21/12/2026** (la 0.34.0 è uscita in locale; run manuale `50782036004` sul suo commit): test e Lint verdi, 11
  pacchetti su 12, l'installer Windows installato e rimosso; il `.dmg` arm64 fermo su `hdiutil: create failed - No space
  left on device`, causa non accertata. `scripts/package.sh` ora dà a `hdiutil` una dimensione con margine e stampa lo
  spazio libero. Seconda prova (`50804198445`): ancora 11 su 12, 42 GB liberi e un altro errore dell'arm64, `Resource
  busy`, noto sui runner macOS (`actions/runner-images#7522`); lo script ora riprova solo quello, fino a cinque volte.
  Terza prova (`50899177493`, commit `7de190cb`): **12 pacchetti su 12**, i due `.dmg` creati al primo colpo e
  verificati (`hdiutil attach`); test verdi sui tre sistemi dopo un rilancio del job Linux (il test instabile LFS, più
  in basso). Nessun `Resource busy` in questa run: i nuovi tentativi restano non provati sul vero errore. Finché la
  release è locale, la run avviata dal push del tag va annullata: ora arriva in fondo e il suo job `release`
  sostituirebbe i pacchetti (la skill `release` lo dice dal 21/12/2026).
  **La 0.34.1 (22/12/2026)**: Matteo ha scelto Actions e di saltare la prova manuale; nella run del tag
  (`51006396589`) test Linux, Windows e Lint verdi, ma il test macOS annullato da GitHub senza partire (*The job was not
  acquired by Runner of type hosted even after multiple attempts*, runner macOS arm64 esauriti), quindi build e
  `release` saltati. La release è uscita in locale (10 pacchetti, senza macOS). Rilancio delle 09:07 UTC (tentativo 2):
  stesso errore dopo 15 minuti in coda. **Resta**: `gh run rerun 51006396589
  --failed` quando ci sono runner macOS; il job `release` trova la release e fa solo `gh release upload --clobber`
  (aggiunge i due `.dmg`, sostituisce gli altri 10 file e `SHA256SUMS.txt` con quelli di Actions), poi
  `gh release edit v0.34.1 --notes-file …` per togliere la riga *macOS builds are not included*.
  **La 0.35.0 (25/12/2026): uscita da Actions**, run `51798697290`, 12 pacchetti e `SHA256SUMS.txt` verificati dopo averli
  scaricati. Tre tentativi: nel primo nessun Mac per i due `.dmg` (annullati dopo 15 minuti), nel secondo l'immagine x86_64
  non si è montata (`Resource temporarily unavailable`), nel terzo tutto verde; i test non sono stati rifatti. Da qui la
  decisione D31, il controllo del `.dmg` che riprova quell'errore, e il commit di release che su `main` non fa più girare i
  test (li fa il tag). Il rilancio della 0.34.1 non serve più. **Non ancora visto girare**: le due modifiche al workflow,
  fino alla prossima release.

- [ ] **`scripts/test-guard-with-git.sh` risolve una cartella relativa dalla radice del repository, non
  da dove lo si lancia** ([`reviews/REVISIONE_RELEASE_0.31.0.md`](reviews/REVISIONE_RELEASE_0.31.0.md), minore 24, solo lettura): fa `cd "$(dirname "$0")/.."` prima di
  `[[ -d "$wanted" ]]`; con un percorso assoluto, l'esempio di `docs/DEVELOPMENT.md`, va. **Fatto
  quando** `scripts/test-guard-with-git.sh ./bin` lanciato fuori dalla radice prende quella `./bin`.
  **S.**
- [x] **Portachiavi nelle prove dell'app** — fatto il 18/12/2026 (fase 3b del piano 0.34): con
  `CTRLGIT_CONFIG_DIR` il servizio è `CtrlGit (<cartella assoluta>)` (`credential_cache::keychain_service_for`), anche
  per l'helper delle credenziali di git, che eredita l'ambiente; chi usava la variabile riscrive i token una volta
  (CHANGELOG, README, guida). Sblocca le prove di *Gestione credenziali* e di `Esc` sopra *Settings* (sezione 2)
  senza toccare le credenziali vere.
- [ ] **Sovrapposizioni con le icone nei test** (era in *Media priorità*): il controllo dei test
  (`layout_problems`) confronta solo testo con testo, e `IconHit` ha solo il centro; la
  versione nel piede delle Impostazioni coperta dal bottone della cartella e il nome di una scheda
  tema sotto i pallini (tutti e due corretti) sono stati visti solo negli screenshot.
- [ ] **Storia a pagine, casi non provati** (review 2026-11-18, sezione 11; era nella sezione 2: test da scrivere su Linux). La
  prova sul grafo mostrato (passo 3 di *La storia lunga*) copre i **cloni shallow** letti a pagine, anche completati a metà,
  confrontati con git riga per riga. Restano:
  - `Reachable` e `Ancestry` contro `git merge-base --is-ancestor` su storie lette a pagine;
  - le storie con **graft**, e quanto costa la lettura in anticipo dove legge git (ogni pagina legge 2 000–10 000 commit in più via
    `git log`): la prova controlla il risultato, non il tempo;
  - il **trascinamento della barra di scorrimento** del grafo (la prova sposta la vista, non trascina la barra);
  - reword e rebase di un commit fuori dal branch di HEAD (B16) rifiutati in modo pulito.
- [ ] **Altri casi non provati** (review 2026-11-18, sezione 11; era nella sezione 2: test da scrivere
  su Linux, la bomba in un container con un limite di memoria): una bomba di decodifica vera
  nell'anteprima Markdown (M21); i menu dei file su un submodule e su una selezione multipla.
- [x] **Il flag globale `inproc` spento dai test senza lucchetto** — fatto il 18/12/2026 (fase 3b del piano
  0.34): `common::in_process_reads()` in `tests/common` prende un lucchetto del binario e rimette le letture in
  process a `true` quando il test finisce, anche fallito; lo usano `test_hooks.rs`, `test_conflict_ops.rs`,
  `commit_template.rs`, `sparse_locally_ignored.rs` e `submodule_push_command_lines.rs`. I file che avevano già il
  loro lucchetto (`nested_repositories`, `discard_protections.rs`, `history_pages.rs`, `working_tree_preview.rs`,
  `submodule_orphan_entry.rs`, `inproc_setting.rs`, `git_autostash.rs`) restano com'erano.
- [ ] **L'hook `rustfmt.sh` e le righe CRLF su Windows** (`.claude/hooks/rustfmt.sh`): sceglie
  `newline_style` guardando solo il file scritto, così un file nuovo in LF che contiene
  `mod common;` fa riscrivere a rustfmt anche `tests/common/mod.rs` in LF (contenuto uguale, ma con
  `autocrlf` il file risulta modificato). Visto dalla verifica su Windows del 27/11/2026.
- [ ] **Due modi di spezzare la riga di comando**: `ops::index::command_line_batches` e
  `git::exec::command_line_runs` (passata Windows) hanno lo stesso limite e stime diverse per
  argomento (+16 e +3): unificarli.
- [ ] **Clippy per Linux prima di una release fatta da Windows**: senza Actions va lanciato
  in Docker `rust:1-trixie`. Fatto: il passo scritto nella skill `release`, sezione *Release without
  Actions*.
- [ ] **Il binario `ctrlgit` fuori da clippy per macOS** (`mimalloc` vuole un compilatore C per
  macOS): `mimalloc` solo fuori da macOS, o un compilatore C nel toolchain incrociato; poi il
  binario nella `verify`. È anche il primo passo per una build macOS da provare (sezione 2).
- [ ] **Firma del codice**: installer Windows e app macOS non firmati (SmartScreen e Gatekeeper
  avvisano al primo avvio). Dalla fase 9 della 0.33 la guida (*Installing and First Launch*), il README
  (*First launch warnings*) e la pagina di ogni release (`packaging/release-notes.md`, aggiunto alle note
  dalla skill `release` e dal workflow) dicono che cosa mostra SmartScreen, *More info → Run anyway* e come
  verificare il file con `SHA256SUMS.txt`. Restano fuori, con il perché:
  - **Gatekeeper**: dalla 0.35.0 le release hanno i `.dmg`, e README, guida e `packaging/release-notes.md` dicono solo che
    macOS ferma l'app al primo avvio. I passi per aprirla si scrivono dopo averli visti su un
    Mac vero (il CHANGELOG della 0.15.0 diceva *Privacy & Security → Open Anyway* dal macOS 15);
  - **l'avviso del browser al download** (Edge può dire che il file *isn't commonly downloaded* e chiedere
    *Keep*): non scritto, perché non l'abbiamo visto con un installer di CtrlGit e le voci cambiano con le
    versioni di Edge. Si scrive quando qualcuno lo vede, con le parole che mostra;
  - **la finestra di SmartScreen vista con l'installer di CtrlGit**: i testi vengono dalle parole che
    Microsoft usa, non da una schermata nostra (la fase 8 ha copiato i file via SSH, senza il segno del
    download). Si prova sul nodo Windows: il segno con `Set-Content -Stream Zone.Identifier` (`ZoneId=3`)
    sull'installer, poi aprirlo dal desktop; se le parole differiscono, i tre testi cambiano insieme.
    Smart App Control (Windows 11) è scritto nella guida senza averlo visto, per lo stesso motivo.
  **Fatto quando** l'installer è firmato e SmartScreen non avvisa più; allora i tre testi cambiano insieme.
- [ ] **`chrono` non più mantenuto** (RUSTSEC-2026-0543, 22/11/2026): nessuna versione corretta,
  ignorato in `deny.toml` con il motivo. Passare a `jiff`, già nell'albero delle dipendenze
  con `gix-date` (37 riferimenti in 14 file: date dei commit, reflog, blame, bisect, grafo,
  Bitbucket) e togliere l'eccezione.
- [ ] **`trash` non più mantenuto** (21/12/2026): la 5.4.2 del 13/12/2026 è l'ultima versione e il repository su GitHub
  è archiviato; nessun avviso RUSTSEC per ora. **Presa nella 0.35** (deciso da Matteo il 23/12/2026, misure alla voce *La
  0.35*, punto 3): è più veloce della 5.4.0 e ne corregge due blocchi; restare indietro non toglieva il problema. Se arriva
  un avviso, *Dependencies* diventa rossa. A CtrlGit serve solo *sposta questi file nel Cestino*. Le strade, viste il
  23/12/2026:
  - `dua-trash` 0.1.0 (MIT, dello stesso autore, uscito lo stesso giorno per il suo `dua-cli`): piccolo, un elemento per
    chiamata, con l'esito di ognuno e il percorso nel Cestino. Il candidato migliore. Da verificare: su Linux accetta solo
    un Cestino sullo stesso filesystem (niente ripiego su quello della home), i percorsi lunghi e i nomi ambigui su
    Windows, il tempo;
  - codice nostro: poche righe su Windows (`RecycleItem`) e macOS (`NSFileManager`), di più su Linux;
  - una copia della 5.4.2, solo come ripiego. Gli altri crate trovati sono solo per Linux o quasi senza utenti.

  Con il sostituto va deciso anche: un file di nome `aux.txt` su Windows, e su Linux un collegamento simbolico con il
  Cestino su un altro filesystem, oggi fermano tutto lo scarto; l'esito per elemento permetterebbe di scartare gli altri
  file, e di controllare che ognuno sia nel Cestino prima che git parta. Il messaggio per un file tenuto aperto (*would
  take the files before it and stop there*) è inesatto su Windows, dove il Cestino prende anche i successivi. Il testo
  del rifiuto è ancora grezzo (minore 23 di *Conflitti in coda, Cestino e commenti*). **Fatto quando** gli scarti passano
  dal sostituto, con `bench_discard` prima e dopo su Windows. **S–M**.
- [ ] **Test instabile `inproc_setting`**: in un giro su tre, sotto carico, la lista dei ref
  passa a `git for-each-ref`. Il test ora dice il motivo nel messaggio; non riprodotto nella
  fase 3 del piano delle correzioni piccole (60 giri del binario sotto carico, 21/11/2026) e
  nessuna causa trovata leggendo il codice: la si cerca la prossima volta che capita. Visto di
  nuovo su Windows il 21/11/2026 (suite su `main` con un'altra compilazione in parallelo):
  `["for-each-ref"] ran in process`, e tutti i fallback dicono "the repository's configuration
  changed while it was opened". Pista: una lettura in-process partita con le letture spente, o il
  config del repository riscritto da un test vicino mentre è aperto. Passato nella suite nativa
  Linux del 21/11/2026 (omarchy), nessun avvistamento dopo. Da chiudere se non si rivede entro le
  prossime tre suite complete. **18/12/2026 (fase 3b del piano 0.34)**: i test di `ctrlgit-core` non leggono più il
  `~/.gitconfig` e il file di sistema veri, che ogni processo della macchina condivide (un'altra sessione, un'altra
  suite), ma file vuoti loro (`src/test_isolation.rs`); e un `~/.gitconfig` che git non legge, perché
  `GIT_CONFIG_GLOBAL` lo sostituisce, non conta più come configurazione cambiata (`user_config_files`). È la pista più
  probabile per *changed while it was opened*, non una causa provata: 40 giri del binario, tre alla volta, tutti
  passati. Resta la regola delle tre suite.
- [x] **Test instabile `diff_file_view__e2e_a_file_closed_frees_its_text`** — fatto il 21/12/2026 (fase 9b): il test
  aspetta il thread della sintassi con `run_until`; con quel thread rallentato di 300 ms passa, prima falliva. (`e2e_tests/file_views.rs:447`, CI Windows, run
  `50594331314`, 20/12/2026; minore 35 di [`reviews/REVISIONE_MIRATA_0.34.md`](reviews/REVISIONE_MIRATA_0.34.md)). **Causa
  provata**, un difetto del test: il thread che colora la sintassi (`syntax.rs`, `run_job`) tiene ancora il testo del
  file chiuso e `Driver::settle` non lo aspetta; con quel thread rallentato di 300 ms fallisce allo stesso modo. È nella
  fase 9b. **Fatto quando** passa anche con quel ritardo. **S.**
- [ ] **Test instabile `e2e_pull_requests_turned_off_mid_read_ignore_the_late_answer`** (`e2e_tests/remotes.rs`, CI
  Linux, run `50316049401` tentativo 1, 18/12/2026; fase 4b del piano 0.34, **non riprodotto**). Fallisce l'ultima
  asserzione (`remotes.rs:3170`), non quella dopo lo spegnimento: riaccese le pull request, la lista arriva (`asked == 2`)
  ma due frame dopo la sezione dice *PULL REQUESTS (1) Loading...* invece di *#12: Fix the build*. Quindi è partita
  una **terza** lettura dopo la seconda risposta, e il server del test la tiene ferma (aspetta un terzo `release`).
  Chi la fa partire non è trovato: leggendo il codice, le sole vie dopo una lista letta sono un refresh completo
  (`refresh_state_with_status`, che chiama sempre `auto_load_pull_requests`, anche da `pending_full_refresh`), un
  refresh completo con `prev_forge != detected_forge`, il cambio di scheda, la palette, i clic; da guardare per prime
  `messages.rs:984-990`, che gira su ogni risposta di refresh con uno stato nuovo, anche incrementale, e
  `pending_full_refresh` (`messages.rs:1415`, `refresh.rs:219-222`). Il figlio sulla CI
  è durato 0,38 s: niente fetch automatico (3 s) né refresh periodico (5 s). Provato, sempre 2 letture: 30 giri sotto
  carico (12 processi che girano a vuoto su 6 core), 96 giri a 12 copie per volta, tre suite e2e intere di
  `ctrlgit-ui` con la traccia (backtrace di ogni `load_pull_requests_in`, ogni refresh avviato, pendente e ricevuto),
  16 giri con il thread del refresh (50–1000 ms) o quello delle pull request (200–300 ms) rallentati apposta. Non
  viene dalla 3b: il test è del 21/11 e la 3b non tocca pull request né refresh. **Decisione di Matteo** (18/12/2026,
  fase 4b): le asserzioni diventano diagnostiche. Se falliscono, dicono quante letture hanno raggiunto il server e,
  per ogni lettura partita, l'epoca, se un refresh era in corso o in attesa e la catena delle chiamate fino al codice
  del test; per ogni risposta, se è stata presa o scartata, con l'errore se ce n'è uno (`src/test_trace.rs`, solo nei
  test: i simboli si leggono solo per il messaggio). **Prossimo passo**:
  al prossimo fallimento sulla CI, leggere nel messaggio chi ha avviato la terza lettura e correggere la causa.
- [ ] **Test instabile `branch_drag_and_drop__branches_diverged_atop_a_history_longer_than_the_page_are_said_diverged`**
  (`e2e_tests/branch_drag_and_drop.rs:694`, CI macOS, run `50316049401` tentativo 1, 18/12/2026; fase 4b del piano
  0.34, **non riprodotto**). Con `initial_load_commits: 100` il grafico ha 305 righe, cioè tutta la storia, subito
  dopo `Driver::open_with_config`, e nel figlio non è partito nessun processo git oltre ai due `config --list` (uno per
  ciascuna delle due app che `open_with` costruisce): le righe in più vengono da una lettura in processo, quindi da
  `load_more_commits` (una pagina aggiunta, o la storia riletta con un limite più grande). Sul nodo Linux il grafico non
  chiede mai la pagina: traccia di `wants_more` e di `load_more_commits`, 24 giri sotto carico, 12 con eventi del
  watcher finti subito dopo l'apertura (come FSEvents, che consegna in ritardo), 3 con ogni git rallentato di 0,4 s
  (le date dei commit "adesso" cambiano rapporto con quelle fisse del 2023), 6 con il refresh rallentato di 200–800 ms:
  nessuna richiesta. La cache delle prime pagine (`KEPT_FIRST_PAGES_BY_ROOT`) ha il limite nella chiave: non è lei.
  È lo stesso innesco senza causa di `e2e_tests/graph.rs:374` (*the suite once found 550 rows on a loaded machine,
  from a trigger not found*), dove il test lo tollera. Se è un difetto vero, all'apertura su una macchina lenta si
  legge una pagina in più. Non viene dalla 3b (test del 13/12). **Decisione di Matteo** (18/12/2026, fase 4b):
  l'asserzione diventa diagnostica, come quella del test qui sopra. Se fallisce, dice le righe e il `commit_limit`, poi
  ogni lettura completa applicata (righe, `has_more`, limite) e ogni richiesta di altre righe: quante, se aggiunte come
  pagina o con la storia riletta, perché il grafico le ha chieste (le righe disegnate vicino alla fine, la riga in
  cima da ritrovare, un clic) e la catena delle chiamate fino al codice del test; e ogni pagina scartata o non
  aggiunta. Se dice che la prima lettura completa ha già dato tutte le righe con il limite 100, la causa è nel core
  (`page_len`, la prima pagina tenuta in `repo.rs`), che queste note non seguono. **Fallito di nuovo** sulla CI
  macOS della PR #17 (18/12/2026), e il messaggio dice la causa: la prima lettura dà 100 righe, poi il grafo chiede
  500 commit perché ha disegnato le righe 0..102 *near the end of 102*: l'area del grafo misurava `[8510.9 8915.9]`
  (larghezza e altezza, `ui.clip_rect().size()`), cioè circa 8 900 pixel di altezza, abbastanza per disegnare tutte
  le 102 righe in un fotogramma; la pagina aggiunta porta le righe a 305. La richiesta viene da `load_more_commits`
  (`refresh.rs:300`) chiamato dal disegno del grafo (`graph_tab.rs:1791`). Ora il messaggio dice *clip size*.
  **Prossimo passo**: capire perché su macOS la finestra di prova è così alta (la dimensione dello schermo che il
  `Driver` dà a egui, o la scala), e farla uguale sui tre sistemi, o far controllare al test le righe prima del primo
  disegno del grafo.
- [ ] **Test instabile `submodules::e2e_a_nested_repository_with_no_commit_has_its_menu_off_before_its_panel_is_read`**
  (trovato nella fase 4b del piano 0.34, 18/12/2026, una volta in tre suite e2e intere sul nodo Linux, senza carico in
  più): *its panel was read already: the test checks nothing* (`submodules.rs:1991`). Il pannello è già letto quando il
  test controlla il menu frame per frame. Non cercato: fuori dai quattro test della fase.
- [ ] **Test instabile `stop_view::operation_panel__a_rebase_stopped_at_an_edit_or_a_break_says_no_conflict`**
  (trovato nella fase 4b del piano 0.34, 18/12/2026, sul nodo Windows, una volta: i test di `ctrlgit-ui --lib`, 1536
  passati e questo fallito). Fallisce `run_until("the break read")` dopo 30 s (`stop_view.rs:756`): dopo
  `git rebase --continue` fuori dall'app e `refresh_incremental`, lo stato non dice mai fermo a un `break` senza
  commit. Non viene dalle note diagnostiche della fase 4b: il repository ha due commit, nessun servizio e nessuna
  pagina in più, quindi nessuna nota con backtrace; nella suite Windows intera della stessa fase era passato. Non
  rilanciato finché passa. **Prossimo passo**: capire se la lettura incrementale può non vedere il passo del rebase
  (granularità degli mtime su Windows, `operation_detail` letto prima che git scriva `done`), con una prova che lo
  riproduca.
- [x] **Test instabile `changes::e2e_committing_everything_selects_the_new_commit`** — fatto il 19/12/2026 (fase 8 del
  piano 0.34). La causa era il test: leggeva `before` dopo il clic, quando a volte il commit era già arrivato. Ora lo
  legge prima. Passa sulla CI macOS della PR 19 (run 50548511027).
- [x] **Test instabile `file_views::diff_file_view__e2e_a_file_too_large_is_read_only_when_asked`** — fatto il
  19/12/2026 (fase 8 del piano 0.34; CI macOS su `main` a `4cd42a1e`, run 50517935097). La causa era il test: un file di
  un commit si legge su un thread suo (`open_file_at`, `editor_revision_read`), che `Driver::settle` non aspettava; con
  quella lettura ritardata di 300 ms fallivano in quattro. Ora `settle` la aspetta. Passa sulla CI macOS della PR 19
  (run 50548511027).
- [x] **Test instabile `file_views::history_blame__e2e_a_file_not_committed_says_so_and_the_next_has_its_blame`** — fatto
  il 19/12/2026 (fase 8 del piano 0.34; CI Windows su `main` a `4cd42a1e`, run 50517935097, nella suite e da solo). La
  causa era il test, dello stesso genere: i dettagli del commit scelto e il diff del file scelto si leggono su un thread
  loro (`latest.rs`, `detail_reader` e `diff_reader`), che `Driver::settle` non aspettava. Con quelle letture ritardate
  di 300 ms fallivano questo e altri due (`diffs::e2e_a_match_on_the_first_line_…`, `diffs::e2e_the_diff_keeps_its_line_…`);
  ora `settle` le aspetta e con lo stesso ritardo passano tutti i 1632. Passa sulla CI Windows della PR 19 (run
  50548511027).
- [x] **Test instabile `layout::fd_long_name_dialogs_at_the_narrowest_window`** (questo nodo, una volta, 19/12/2026) —
  fatto nella stessa fase. La causa era il test: *Repository refreshed* esce dalla barra di stato dopo 5 secondi, e se
  usciva a finestra aperta il nome del branch che si spostava era preso per un testo della finestra.
- [x] **Test instabile `a_config_edit_made_outside_the_app_just_before_a_read_is_seen`** — corretto il 24/12/2026
  (*La 0.35*, punto 5b): era un limite del prodotto. Un file di configurazione scritto da meno di 3 secondi si legge
  anche nel contenuto, come fa git con l'indice *racy*.
- [ ] **Due scritture nello stesso istante, con la stessa dimensione, dove si confrontano solo ora e dimensione**
  (24/12/2026, dal punto 5b della 0.35, che ha corretto la configurazione e il controllo di fiducia): restano
  l'impronta del refresh (`gitdir::history_fingerprint`: un ref sciolto è sempre di 41 byte; `repo::working_digest` e
  l'indice) e l'editor (`inspector/code_editor.rs`, `file_stamp`). Se un ref o un file cambia due volte entro il passo
  dell'orologio (4 ms su Linux, 16 su Windows) e il refresh legge in mezzo, la finestra mostra il primo valore finché
  non cambia altro; nell'editor un salvataggio può scrivere sopra la seconda modifica di un altro programma. Mai visto.
  Rileggere il contenuto come per la configurazione apre un file per ogni ref appena arrivato (dopo un fetch di
  migliaia di rami, migliaia di file, due volte). `gitdir::may_change_unseen` dice già quali sono in dubbio.
  **Fatto quando** un test per ciascuno scrive due volte con la stessa ora e la seconda si vede, con i tempi del refresh
  prima e dopo un fetch di 5 000 ref su Windows. **S–M.**
- [ ] **Test instabile `a_cancelled_submodule_update_leaves_the_submodule_at_its_commit_and_no_lock`**
  (`tests/cancelled_checkout.rs`, nodo Windows, 24/12/2026, una volta su quattro suite intere): *the update ended before the
  cancel*, git è finito prima di scrivere tre file. Da solo passa 40 volte su 40, e 12 su 12 con un'altra copia accanto;
  quel giorno il nodo era cinque volte più lento del solito. Il test non diceva che cosa avesse risposto git: ora lo dice.
  **Ricapitato il 29/12/2026**, due volte su 52 (una nella suite intera, una da solo): git risponde `Ok(())`. Non è il solo:
  nello stesso giro si piantano gli altri tre test con il filtro lento (`sleep 0.2; cat`), il gruppo dura 17 e 36 minuti
  invece di 21 secondi, e un `git status` lanciato dal test vede modificati quasi tutti i file: i filtri avviati da git con
  `sh` sembrano finire bene senza scrivere niente (dedotto, non visto). Il commit prima: 0 su 50. Git da solo, senza
  CtrlGit, con tre `checkout` fermati a metà: 0 su 60. **Prossimo passo**: far scrivere al filtro dei test una riga in un
  file di log a ogni avvio e a ogni fine, e lanciare il gruppo finché cade. **Fatto quando** si sa perché git finisce prima
  e il test, o il codice, ne tiene conto.
- [ ] **Test instabile `diffs::e2e_settings_lfs_actions_run_on_the_job_queue`** (CI su `main` a `e7f09d5e`,
  18/12/2026: fallito su Linux e su macOS al primo tentativo, passato su tutti e due al rilancio; Windows verde; di
  nuovo il 21/12/2026 su Linux nella prova manuale `50899177493`, stesso codice e stessa immagine del runner di una run
  verde di sei ore prima, passato al rilancio). Dopo
  il clic su *Prune LFS Cache Now* `lfs_actions_pending` è 0 invece di 1 (*queued, not run in the click's frame*,
  `diffs.rs:734`): il job non risulta in coda nel frame del clic. Il test fa la sua parte vera solo dove `git-lfs` è
  installato (i runner di GitHub), quindi sul nodo Linux, senza `git-lfs`, passa sempre. **Prossimo passo**:
  riprodurlo con il `git-lfs` ufficiale nel `PATH` (come per le prove dal vivo di LFS) e sotto carico, e capire se il
  clic arriva prima che la sezione sia disegnata o se il job finisce nel frame stesso.
- [ ] **Test e2e che finiscono mentre un job scrive ancora** (fase 4b del piano 0.34, 18/12/2026). Un discard con il
  cestino sposta i file nel cestino *prima* di `git restore`, che poi scrive `.git/index.lock`: i test che aspettavano
  solo i file spariti finivano con il job ancora in corso (20 giri su 20, `index.lock` già presente in 11), e sulla CI
  macOS il lock restava nell'area mentre la si cancellava. Corretti i tre di `e2e_tests/changes.rs` che lo facevano
  (aspettano `jobs_and_their_refresh_done`). Resta da passare gli altri test che chiudono su una condizione del disco
  dopo un'azione che lancia git, o da far aspettare al `Driver`, quando la prova finisce, che nessun job giri più (con un
  limite, e non durante un panic).
- [ ] **Commento fuori posto in `git/inproc.rs`** (fase 3b, trovato nella fase 4b): il commento `///` di
  `the_pool_still_serves_after_a_panic_poisoned_its_lock` è finito sopra il test nuovo
  `the_user_configuration_is_the_global_file_git_reads`, che non ne ha uno suo. Da rimettere a posto.
- [ ] **`exercise_window` alla finestra minima** (review 2026-11-18, fase 11): `Driver::window`
  conta come "dentro" un dialogo anche i controlli della finestra principale che copre; per
  provare tutti i dialoghi a 800×500 servono i controlli presi dall'albero di AccessKit (review
  2026-11-25, sezione 4 e fase 7: ancora così, a 727×545 clicca la finestra principale; il
  `Driver` legge ora "disabilitato" da AccessKit, `Driver::enabled`).
- [ ] **Copertura**: `forge.rs` è il file del core più scoperto, `app.rs` in assoluto (14/11/2026,
  senza misura). Fatto: misurarla con `cargo llvm-cov` (comando in `docs/DEVELOPMENT.md`) e portare
  `forge.rs` sopra una soglia decisa con test contro un server finto.
