# Revisione mirata della 0.37, 01/01/2027

**Esito: la 0.37 può uscire**, con le correzioni di questa rilettura. A `f371077e` non conveniva: nessun difetto nuovo perde lavoro, ma un clic nel grafo poteva cadere sul commit accanto più spesso che nella
0.36, e una scelta fra i trovati poteva cambiare da sola. I due difetti decisi da Matteo sono corretti, e così ciò che è nato o peggiorato dopo la 0.36; cinque difetti che c'erano già sono corretti qui per sua
scelta, uno dei quali **perdeva lavoro** (*Pop* con il registro degli stash non apribile). Il resto è minore, ed è in roadmap.

È il diff `v0.36.0..f371077e`: 16 commit, 185 file, le fasi 1 e 2 del [piano per radici](PIANO_PER_RADICI.md) e i passi 2–5 della storia lunga
([roadmap](../ROADMAP.md)).

## Com'è stata fatta

- **Un seme di build** per la 0.37 e uno per la 0.36.0, copiati con reflink per ogni agente: «c'era già» vuol dire **eseguito sulla 0.36.0**, salvo dove è detto *letto*.
- **Sette lettori in parallelo**: a ciò che non si legge e *reftable*; b operazioni ferme, comandi, fiducia; c storia, aggiornamento, pagine; d linee, vista, selezione, con `f371077e` riga per riga; e
  ricerca e salto a un commit; f testi; g processi git, thread, memoria.
- **Tre contro-revisori**: v ha rifatto da zero, prima di leggere i rapporti, i sei difetti importanti che c'erano già; w e y hanno provato a rompere le correzioni, y in quattro giri, l'ultimo sulle ultime righe.
- **Il kernel intero nella finestra vera** (1,5 milioni di commit, Xvfb), la 0.37 accanto alla 0.36.0.

## I difetti corretti

Ognuno è stato riletto da chi non l'ha scritto, e ha un test visto fallire prima, salvo questi, senza un test loro: g2 (le aperture contate da un lettore, solo su Linux), k2 (guardato nella finestra vera), le
frasi, e dentro v1 e v2b il clic che arriva prima del fuoco e la voce *Check out 'x' (Fast-Forward to …)*.

### Decisi prima della rilettura

| | Che cosa | Correzione |
| :--- | :--- | :--- |
| D1 | Con filtro per cartella e *First-Parent* insieme *Show in Graph* non trova un merge che il grafo ha (anche nella 0.36) | La posizione si conta con `--parents`, come il grafo è letto. 11 067 posizioni su 30 storie a caso, tutte giuste; il seme 1200148 non dà più grafi sbagliati |
| D2 | La finestra rifaceva le linee da sé con gli stash illeggibili mentre la storia si muove, e uscendo da una ricerca con la storia illeggibile | Le prime su `ctrlgit-bg-lines`, le seconde sul thread dell'aggiornamento, che le porta insieme alle righe: così non c'è un momento senza linee. 3 000 incroci a caso, 0 linee dalla finestra |

### Nati o peggiorati nella 0.37

| | Gravità | Che cosa |
| :--- | :--- | :--- |
| d1 | importante | Un clic nel grafo prende il commit accanto a quello premuto, se il grafo si sposta fra pressione e rilascio. C'era già; la 0.37 lo peggiorava (25 clic sbagliati su 353, erano 13) |
| g1 | importante | Con più commit scelti fra i trovati, a ricerca chiusa parte un git per ogni commit, di nuovo a ogni commit o fetch, e la finestra scorre tutte le righe per ognuno |
| e1 | importante, raro | `↓` sull'ultimo trovato e un clic su un altro prima che arrivi la pagina: la scelta passa da sola al commit sotto quello cliccato |
| e2 | minore | Un commit che il grafo non mostra non è più scelto al primo commit fatto |
| a2, a3 | minori | Con le modifiche illeggibili un sottomodulo tolto resta in elenco, e un worktree nuovo non si vede |
| b3 | minore | Un messaggio in ISO-8859-1 perde gli accenti quando *Continue* riprende un commit in cui git era stato ucciso |
| b4 | minore | La domanda sui comandi di un rebase arriva anche quando la risposta può essere solo un rifiuto |
| g2 | minore | Tre aperture di file per ogni worktree collegato a ogni giro: ora una, su Windows |
| f | testi | Nove frasi del `CHANGELOG`, sette della guida, due dell'app; tre difetti annunciati come corretti che la 0.36 non aveva |
| k1, k2 | minori | Il filtro dei riferimenti non diceva dei risultati nelle sezioni chiuse; l'avviso *too far to load* era tagliato a 1280 punti |

### C'erano già nella 0.36, corretti qui per scelta di Matteo (01/01/2027)

| | Che cosa | Correzione |
| :--- | :--- | :--- |
| v1, v2 | Lo stesso clic sbagliato nella barra laterale, nei file e nei menu: *Create Branch Here…* poteva fare un checkout | Ciò che è letto aspetta il rilascio del tasto; in un trascinamento lungo la finestra resta ferma. Se il puntatore o il fuoco lasciano la finestra si applica subito |
| v3 | *Pop* della barra, con il registro degli stash non apribile, toglie dall'elenco tutti gli altri: l'unico che **perde lavoro** | Cerca lo stash mostrato, come il menu, e rifiuta con una frase vera |
| v3 | Con quel registro rovinato CtrlGit mostra zero stash senza dirlo, e dimentica i nascosti | Una nota lo dice e restano gli ultimi letti. Non in un worktree di un `clone --mirror`, che è sano. *Stash* resta acceso |
| v5 | Con il repository sparito e il grafo in fondo, una lettura intera a ogni fotogramma (171 in 3 secondi) | Niente pagine finché una lettura non riesce, poi riprende da solo |
| v4 | Se `HEAD` va e torna durante una lettura resta «HEAD staccato» fino a F5 | L'impronta conta anche la data di `HEAD` |
| v2b | *Fast-forward* compare nel menu quando git risponde, e sposta le voci sotto | C'è da subito, spento fino alla risposta |

**Che cosa hanno cambiato i contro-revisori.** In ogni giro hanno trovato difetti nati dalle correzioni o lasciati a metà; i più seri, tutti corretti con un test: un commit riscritto restava scelto con i dettagli
vecchi; il registro degli stash rovinato solo nell'ultima riga non era detto, e *Pop* metteva nei file uno stash e ne toglieva un altro; un clic durante il *Performance Report* lo bloccava; la via d'uscita scritta nella frase
sugli stash non funzionava (`git stash store` di quello che `refs/stash` nomina già non fa niente, e non lo dice); con *Read backend: Git only* la nota mancava; un rilascio del mouse perso lasciava ferma la finestra.
Lungo la strada è corretto anche un difetto che c'era già: con il registro che finisce a metà riga, *Stash* e il checkout con autostash portavano via le modifiche e non le rimettevano; ora rifiutano prima. Ciò che hanno trovato di minore e non è corretto è in roadmap.

## Che cosa regge

- **Storia e aggiornamento**: circa 7 500 stati su 94 storie a caso contro `git log`, in otto tipi di repository (anche *reftable*, SHA-256, *shallow*): 0 sbagliati.
- **Ricerca**: 10 080 domande su 28 storie, i due motori uguali in elenco, ordine e conteggio; 13 167 ricerche messe in pari uguali a una da zero.
- **Operazioni ferme**: 1 460 a caso con tre versioni di git, 1 851 passi: nessun commit e nessuno stash automatico perso. La domanda sui comandi mostra tutti e soli quelli che gireranno (837 passi).
- **Parti illeggibili**: 450 storie con danni e riparazioni contro uno stato letto da zero; nessuna parte resta segnata dopo la riparazione. 60 storie uguali in file e in *reftable*.
- **Processi git**: uguali alla 0.36 per ogni gesto comune; 0 git e 0 letture contate sul thread della finestra. La memoria non cresce in 270 giri su 30 000 commit.
- **Linee in ritardo**: clic, frecce e *Shift+clic* prendono sempre la riga disegnata.

## Il kernel, accanto alla 0.36.0

Finestra vera su Linux, copie di un kernel intero senza commit-graph, 1–3 giri per misura; i primi due gruppi con altri agenti al lavoro sulla macchina.

| | 0.36.0 | 0.37 |
| :--- | ---: | ---: |
| apertura, fino ai file cambiati | 4,1–5,0 s | 3,6–5,8 s |
| un clic su un commit, fino ai dettagli | 0,35–0,51 s | 0,25–0,35 s |
| cercare `usb` in tutta la storia | 1,6–2,2 s, fermo a 2 000 | **0,4–0,5 s** i primi, tutti contati in 17–18 s |
| cercare `author:torvalds usb` | 22–28 s | **0,5 s** i primi |
| un tag di quattro anni fa, fino ai dettagli | 1,4–1,5 s, e il grafo carica in silenzio | 0,3 s, e dice che è troppo in basso |
| *Show in Graph* su quel tag | non c'è | 0,2 s |
| stage, poi commit, con la prima pagina | 0,7 e 0,3 s | 0,8 e 0,3 s |
| tenere *Fine* per 20 secondi | fino a luglio–settembre 2024 | uguale |
| memoria dopo | 1,6–1,7 GB | 1,6–1,7 GB |
| una modifica fatta fuori, vista | 4,9 s | 5,8 s |

Ciò che cambia con tutta la storia caricata (la prima modifica, uno stage, un commit) è misurato in [`STUDIO_PRIMA_MODIFICA_0.37.md`](STUDIO_PRIMA_MODIFICA_0.37.md).

**Le quattro note della regia.** Il filtro dei riferimenti e l'avviso tagliato sono corretti (k1, k2). La *Git Console* è rossa perché git verifica i commit firmati con chiavi SSH, riesce, e avvisa che
su quel computer manca `gpg.ssh.allowedSignersFile`: uguale nella 0.36, in roadmap. Il ritardo di qualche secondo sulle modifiche fatte fuori viene da un giro ogni 5 secondi: CtrlGit sorveglia solo la
cartella Git, e i file li rilegge a tempo, o subito se la finestra torna in primo piano. Toglierlo vuol dire sorvegliare tutte le cartelle di lavoro, circa 6 000 nel kernel su Linux: **M**, in roadmap.

## Prove sul codice finale

**La prova del grafo**, in release:

| | storie | grafi confrontati | sbagliati | linee rifatte dalla finestra |
| :--- | ---: | ---: | ---: | ---: |
| Linux, le 120 di sempre | 120 | 9 880 | **0** | **0** |
| Linux, semi 1300000–1300479, mai usati | 480 | 39 022 | **0** | **0** |
| Linux, il seme 1200148 (2 sbagliati prima) | 1 | 78 | **0** | **0** |
| Windows, le 120 di sempre | 120 | 9 874 | **0** | **0** |
| Windows, semi 1300000–1300479 | 480 | 39 003 | **0** | **0** |
| Windows, il seme 1200148 | 1 | 78 | **0** | **0** |

**Le suite complete**, una volta, sul codice finale: **Linux** 4 599 passati, 0 falliti, 61 ignorati (con git-lfs 3.8.1 nel PATH); **Windows** 4 399 passati, 0 falliti, 62 ignorati.
**Nella finestra vera** (Linux, build finale): con un tasto del mouse tenuto giù 7 secondi apposta e un commit fatto intanto da un terminale, il grafo resta fermo e il commit compare al rilascio.
Clippy pulito su Linux, su Windows e sul codice per macOS; `cargo fmt --check` e `docs/spec/check.sh` puliti. Il codice non è cambiato dopo: solo i documenti.

Prima della suite, alcuni test mirati su Windows ne avevano trovati due caduti, tutti e due del test e non dell'app: uno nuovo rinominava una cartella `.git` aperta, cosa che lì non si può, e ora gira solo
altrove; `repo_refresh__a_part_git_cannot_read_is_named_not_empty` dipendeva dal secondo in cui erano fatti i suoi commit (rifatto cadere anche sul codice di prima, con un'attesa).

**I tempi**, prima (`f371077e`) e dopo, `bench_refresh_deep` in release, versioni alternate, due giri, Linux:

| | prima | dopo |
| :--- | ---: | ---: |
| 300 360 commit caricati: uno stage | 0,044–0,055 s | 0,044–0,052 s |
| un commit | 1,46–1,47 s | 1,48–1,53 s |
| la prima modifica: i file, poi la riga nel grafo | 0,04 e 1,09–1,15 s | 0,04 e 1,12–1,14 s |
| il fotogramma peggiore di queste azioni | 9,0 ms | 6,2 ms |
| memoria dopo un commit | 261–310 MB | 261 MB |
| la prima pagina: stage, commit, prima modifica | 42–50, 50–55, 36–39 ms | 44–49, 51–56, 36–43 ms |

Nessun limite accettato è superato. `--parents` non costa niente di misurabile (`drivers/usb` nel kernel: 0,32 s con e senza). Su Windows i tempi non sono stati rifatti.

## In roadmap

Le voci rimaste sono in *I resti della rilettura mirata della 0.37* ([roadmap](../ROADMAP.md)), ognuna con il suo «Fatto quando». La più utile: *Continue* di un `rebase -i` cominciato in un terminale salta i `reword` rimasti e dice *completed*;
correggerlo cambia la lista scritta dall'utente, e per questo è una scelta a parte.

## Non verificato

- **macOS**: solo clippy; la suite gira nella CI.
- **Windows**: la suite e la prova del grafo, non la finestra vera. Da guardare lì: il clic che riporta la finestra in primo piano con l'antivirus acceso, `HEAD` e il registro degli stash tenuti aperti da
  un altro programma, un worktree mosso da un terminale.
- L'installatore di Windows sopra una 0.34 e i token nel portachiavi ([sotto](#laggiornamento-dalla-034)); Git LFS, `gh`, `glab` e ssh veri; il kernel intero su Windows.

## L'aggiornamento dalla 0.34

Provato dalla regia il 01/01/2027 su Linux, su schermo virtuale, con la **0.34.1 pubblicata** e la 0.37 sulla stessa cartella di impostazioni, dove quasi tutte le
116 voci erano diverse dal valore di partenza (tema personale, schede, gruppi, rami nascosti, *First-Parent*, integrazioni, IA).

- **Niente si perde:** aprendo la 0.37 nessuna voce cambia. Il messaggio di commit scritto con la 0.34 è nella cronologia, la finestra ha la stessa misura.
- **La fiducia** data nella 0.34 resta: il repository si apre senza richiederla.
- **A metà di un'operazione:** un merge in conflitto si ritrova com'era. Un rebase con un `exec`, cominciato in un terminale, mostra il comando e chiede prima di
  lanciarlo, poi finisce.
- **Insieme e all'indietro:** con la 0.34.1 e la 0.37 aperte insieme, un'impostazione cambiata in ciascuna resta; la 0.34.1 riapre ciò che la 0.37 ha scritto.

Non provati: l'installatore di Windows sopra la versione vecchia, e i token nel portachiavi.

## Dove sono le prove

Sul nodo Linux, fuori dal repository, nella cartella delle revisioni (`rr-0370`): brief, rapporti, test esplorativi, schermate, tempi.
