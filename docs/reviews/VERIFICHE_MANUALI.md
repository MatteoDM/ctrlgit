# Verifiche manuali ancora da fare

Quello che la review completa (`REVIEW_COMPLETA.md`) non ha potuto provare dal vivo: servono
account, token o sistemi che la macchina della review non aveva. Per ogni voce: cosa serve,
come provarla e cosa ci si aspetta. L'elenco delle verifiche ancora aperte è in
`docs/ROADMAP.md` (sezione 2): quando una voce è provata, annotare qui l'esito e toglierla dalla
roadmap.

## 1. Test Connection con un token valido

**Serve:** un token di prova in sola lettura per ciascun servizio:
- GitHub: `repo` (token classico) o *Pull requests: Read* (fine-grained);
- GitLab: `read_api`;
- Azure DevOps: *Code: Read*, creato per l'organizzazione da provare.

**Come:** *Settings → Cloud & Forge Integrations*, scheda del servizio, incollare il token
(per Azure DevOps anche l'organizzazione in *Host / Server Domain* o in *Account Username /
Organization*), poi **⚡ Test Connection**.

**Atteso:** "Connected as @utente (Nome)" per GitHub e GitLab, "Connected to Azure DevOps as
Nome" per Azure DevOps. Su Azure DevOps la chiamata usa `_apis/connectionData` senza versione
(con `api-version=6.0` falliva sempre con HTTP 400): è il punto più importante da confermare,
anche su un Azure DevOps Server on-premise se disponibile.

Già verificato con un token **non** valido: i messaggi di errore sono corretti per tutti e tre.

## 2. Progetti privati di GitLab e Azure DevOps

**Serve:** il token del punto 1 e un repository privato con almeno una pull/merge request aperta.

**Come:** aprire in CtrlGit un clone del repository privato; sezione *PULL REQUESTS* / *MERGE
REQUESTS* della sidebar: filtri Open/All/Merged/Closed, *Drafts*, clic (dialog), doppio clic
(checkout), menu (*Open in Browser*, *Copy … URL*, *Copy Branch Name*).

**Atteso:**
- l'elenco si carica con il token salvato (senza token: errore 401/404 leggibile, con il
  suggerimento `glab auth login`);
- su GitLab: *Merge Request* e numeri `!N`, checkout nel branch `mr-N`;
- su Azure DevOps: checkout del branch sorgente della PR, che traccia quello remoto (come
  `az repos pr checkout`); per una PR completata con il branch cancellato, il messaggio "is no
  longer on 'origin'".

## 3. CLI `glab` e `az`

**Serve:** `glab` (https://gitlab.com/gitlab-org/cli) e `az` con l'estensione `azure-devops`,
autenticati (`glab auth login`, `az login` / `az devops login`).

**Come:** con i CLI nel `PATH`, ripetere il punto 2. CtrlGit li usa per primi (`glab mr list`,
`glab mr checkout`, `az repos pr checkout`) e passa alle API REST solo se falliscono.

**Atteso:** stesso elenco e stesso checkout del punto 2; con `glab` non autenticato l'errore
mostra la prima riga di `glab` e, tra parentesi, quello delle API REST.

## 4. Windows e macOS

**Serve:** una macchina Windows e una macOS con l'installer della release (o `cargo run
--release`).

**Come:** ripetere a mano le parti che dipendono dal sistema:
- selettore di cartelle nativo (*File → Open Repository…*), *Reveal in File Manager*, editor
  esterno, terminale;
- portachiavi: token dei forge e chiavi AI salvati e riletti dopo un riavvio;
- Git LFS con il git-lfs di Git for Windows / Homebrew: pagina *Settings → Git LFS*, Prune,
  Pull, lock;
- hook git (su Windows *Skip hooks when replaying* usa una cartella vuota dell'app);
- hook che bloccano (piano `PIANO_DISCARD_DROP_HOOKS.md`, 2026-11-25), con hook `sh` eseguiti dal
  git di Git for Windows e con husky in un progetto Node: un `prepare-commit-msg` che fallisce
  senza branch ferma un *Drop 2 Commits…* → nota nel pannello e titolo *Drop Stopped by a Hook*,
  *Continue without hooks* lo finisce, Undo rimette i commit; un `pre-commit` che rifiuta →
  *Commit without hooks*; un `pre-push` → *Push without hooks*; un `post-checkout` che esce con 1
  → checkout riportato come fatto; *Open Hooks Folder* apre `.husky` in Esplora file;
- `Delete` sul grafo con commit selezionati apre *Drop Commits* (su macOS `⌫`), mai mentre si
  scrive in un campo;
- scorciatoie con `Cmd` su macOS (la multi-selezione nella sidebar accetta `Cmd+Click` e
  `Ctrl+Click`).

**Atteso:** come su Linux. I test automatici girano già in CI su tutti e tre i sistemi
(`cargo test --workspace --locked --no-fail-fast`); queste prove coprono ciò che i test non
vedono: la finestra, le finestre di dialogo native e il portachiavi.
