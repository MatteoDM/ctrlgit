# Studio: ciò che non si legge è detto, non mostrato vuoto (0.37, fase 2)

Del 29/12/2026, su `main` a `2b90d6ea`. È la fase 11 del [piano per radici](PIANO_PER_RADICI.md): dice che cosa si fa, che cosa no e
perché, prima del codice. In fondo, *Com'è andata*.

## Che cosa succede oggi

Ogni aggiornamento completo legge il repository a pezzi, un thread per pezzo (`repo.rs`, `assemble_repo_state_with_status`). Se un pezzo
fallisce, il suo errore diventa un elenco vuoto, e la finestra lo mostra come un fatto:

| Pezzo | Se la lettura fallisce oggi | Che cosa ne segue |
| :--- | :--- | :--- |
| Stato dei file | *Working tree clean* | in un merge l'editor dei conflitti si chiude e butta le scelte (STATUSREAD-2) |
| Rami, rami remoti, tag | nessun ramo | *solo* dice «non esiste più» e i rami nascosti sono dimenticati |
| Stash | nessuno stash | |
| Storia | *No commits to show* | |
| Commit su cui si è | `HEAD` staccato, ogni file in stage | *Merge* e *Pull* scrivono i file e poi falliscono |
| Operazione in corso | nessuna | le azioni che la rovinerebbero sono offerte |
| Remoti, sottomoduli, nome ed email | nessuno | *Push* spento, la casella chiede il nome |
| Worktree | detto nella barra laterale | è l'unico già a posto, ma l'elenco si svuota |

Un ramo solo rovinato non fa fallire git: lo salta, con un avviso che nessuno mostra. Sparisce dall'elenco.

**I repository *reftable*** sono un caso a parte: la lettura in process li apre e risponde «non c'è» invece di rifiutarsi, quindi git non è
mai interrogato (FORMATS-1, con STASHSAVE-1, STASHAPPLY-2 e REFS-6). In più alcune letture guardano i file di git, che lì dicono
`.invalid`: il ramo (FORMATS-9), un revert o un cherry-pick fermo (UNDO-8), e l'impronta con cui l'aggiornamento periodico decide se la
storia è cambiata, che lì non cambia mai.

## Il meccanismo

1. **Il nucleo dice la parte non letta e il perché** (`RepoState::unread`, un elenco di parti), invece di un vuoto. Le parti sono nove:
   commit su cui si è, rami e tag, stash, storia, modifiche, operazione in corso, worktree, sottomoduli, remoti, più le impostazioni di git
   che la finestra mostra.
2. **La finestra tiene ciò che mostrava** di quella parte, spostandolo dallo stato di prima (nessuna copia), e lo dice in una nota sopra il
   grafo, con le parole di git, e nel posto della parte. Succede prima di ogni altra decisione presa sullo stato nuovo: così il *solo*, i
   rami nascosti, la selezione e l'editor dei conflitti non vedono mai un vuoto falso.
3. **Le azioni che usano quella parte rifiutano, con il motivo.** Nel nucleo per il commit e l'operazione in corso, dove passano già tutte;
   nella finestra per le altre.
4. **Si riprova da soli**: lo stato dei file a ogni giro, il resto dopo 10 secondi e poi ogni volta dopo il doppio, fino a cinque minuti.

Se il commit su cui si è non si legge, anche le modifiche e la storia contano come non lette: git risponde, ma ogni file risulta in stage.

## Il taglio

**Dentro**: STATUSREAD-2, FORMATS-1 (STASHSAVE-1, STASHAPPLY-2, REFS-6), FORMATS-9, UNDO-8, STATUSREAD-3, STATUSREAD-4; *Merge* e *Pull* con
il file del ramo rovinato rifiutati prima; il ramo rovinato detto sopra il grafo; il guardiano `tests/unread_reads.rs`.

**Fuori, con il motivo**:

- **WINDOWS-2**: va con *Il confine di sicurezza*.
- **Il perché di «settings (could not be read)» nella domanda *Trust This Repository?***: è un'altra lettura, fatta prima che il repository si
  apra. In roadmap, con il suo «fatto quando».
- **Gli altri pannelli** (*Compare*, immagini, *Pull Requests*) e i dischi scollegati: fase 16.
- **STATUSREAD-1** (sparse index): è fra gli *isolati* del piano.
- **Le azioni su un commit scelto per codice** (reset, cherry-pick, drop) restano accese con la storia non letta: rileggono da sole ciò che
  toccano, e un codice non cambia significato.

## Costi

Nessun processo git in più dove tutto si legge. In un repository *reftable* le letture vanno a git: otto processi per un
aggiornamento completo invece di cinque, e uno per il giro periodico, com'era.

## Com'è andata (29/12/2026)

Fatto tutto il taglio. Due cose sono diverse da come erano previste:

- **Un ramo solo rovinato non ferma più il grafo.** Lo studio voleva solo nominarlo; ma git fallisce `git log` per tutti se uno non si legge,
  e tenere la storia di prima avrebbe nascosto i commit nuovi. Ora i rami sani sono chiesti a git uno per uno, e il grafo c'è.
- **L'indice riletto (STATUSREAD-4)**: la prima versione ne teneva una copia sua, e l'apertura era peggiorata (da 97 a 122 ms su 100 000 file),
  perché gitoxide ne leggeva un'altra. Ora la copia è una, la sua, e CtrlGit controlla solo se è ancora quella del file.

- **Un indice rovinato (tagliato a metà)**: git non guarda la somma in fondo al file, e da mezzo indice può elencare file che non ci sono,
  uscendo con 0. CtrlGit la guarda quando la lettura in process rifiuta l'indice, e dice che cosa fare: durante un merge non *git reset*, che
  lo chiuderebbe.

**La contro-revisione** (un agente indipendente, su una copia, quattro letture) ha trovato due difetti bloccanti e nove medi, tutti corretti con
un test visto fallire prima. I due bloccanti: aprendo un repository già rovinato i rami nascosti salvati erano dimenticati per sempre; e il
consiglio per l'indice rovinato avrebbe chiuso un merge in corso.

**Le misure** (`bench_refresh`, mediana di 15, giri alternati; prima = `2b90d6ea`):

| | Linux, prima | Linux, dopo | Windows, prima | Windows, dopo |
| :--- | ---: | ---: | ---: | ---: |
| 30 000 commit, 5 000 modifiche: apertura | 59–60 ms | 60–61 ms | 140–141 ms | 140–141 ms |
| aggiornamento completo | 37 ms | 37 ms | 113–114 ms | 114–115 ms |
| giro periodico | 31–32 ms | 32 ms | 56 ms | 56 ms |
| aggiornamento, indice appena scritto | 42–43 ms | 42–43 ms | 113 ms | 114 ms |
| 100 000 file: apertura | 82–94 ms | 81–83 ms | 188–208 ms | 193–201 ms |
| aggiornamento completo | 55–68 ms | 55–57 ms | 167–170 ms | 167–170 ms |
| giro periodico | 54–67 ms | 54–56 ms | 135–152 ms | 133–158 ms |
| aggiornamento, indice appena scritto | 75–77 ms | 76–78 ms | 184–191 ms | 184–197 ms |
| *reftable*, piccolo: apertura | 2,6 ms, 5 git | 5,1 ms, 8 git | 108 ms, 6 git | 197 ms, 8 git |
| giro periodico | 1,6 ms, 1 git | 1,6 ms, 1 git | 59 ms, 1 git | 59 ms, 1 git |

Le differenze nelle prime otto righe stanno dentro la variazione fra un giro e l'altro; in *reftable* prima il grafo era vuoto.
