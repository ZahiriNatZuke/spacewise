# Guida utente di Spacewise

> English version: [guide.en.md](guide.en.md). Versión en español: [guide.es.md](guide.es.md). Le versioni dicono la stessa cosa; se non coincidono, vale quella spagnola.

Questa guida è per chi non è un tecnico. Spiega, schermata per schermata, cosa fa Spacewise e come usarlo senza
preoccupazioni. I nomi dei pulsanti e delle schermate sono quelli che vedi nell’app in italiano.

## Indice

1. [Che cosa fa Spacewise e che cosa non fa](#1-che-cosa-fa-spacewise-e-che-cosa-non-fa)
2. [Installazione](#2-installazione)
3. [Prima analisi e schermata Riepilogo](#3-prima-analisi-e-schermata-riepilogo)
4. [Esplora](#4-esplora)
5. [Pulizia](#5-pulizia)
6. [Pulizia pianificata](#6-pulizia-pianificata)
7. [Impostazioni](#7-impostazioni)
8. [Aggiornamenti](#8-aggiornamenti)
9. [La riga di comando (spacewise-cli)](#9-la-riga-di-comando-spacewise-cli)
10. [Privacy, problemi e segnalazioni](#10-privacy-problemi-e-segnalazioni)

## 1. Che cosa fa Spacewise e che cosa non fa

Spacewise ti mostra cosa occupa spazio sui tuoi dischi e ti aiuta a liberare ciò che non ti serve: file temporanei,
cache dei programmi, download degli aggiornamenti e cose simili.

Cosa **fa**:

- Misura i tuoi dischi e mostra il risultato in grafici ed elenchi.
- Suggerisce cosa si può pulire, spiegando in ogni caso **cosa perdi**.
- Mostra un’**anteprima** prima di toccare qualsiasi cosa. Finché non confermi, non viene spostato né eliminato nulla.

Cosa **non** fa:

- **Non elimina mai nulla al di fuori delle sue regole.** Pulisce solo posti conosciuti, contenuti in un elenco chiuso
  dentro il programma. I tuoi documenti e le foto non sono in quell’elenco (in Download può solo proporre programmi di
  installazione, da controllare). Le aree di sistema compaiono come protette, con un lucchetto: vengono solo misurate.
  Solo se lo chiedi tu (duplicati o modalità esperto) qualcos’altro va nel Cestino.
- **Ciò che Spacewise pulisce da sé va nel Cestino,** e da lì lo puoi recuperare. Ciò che eliminano gli strumenti
  esterni (npm, pnpm…) e le pulizie da amministratore non ci passa e **non si può recuperare**; l’app lo dice prima che
  tu confermi. L’eliminazione definitiva del resto è facoltativa, solo per poche regole sicure, e chiede una conferma in
  più (vedi [Pulizia](#5-pulizia)).
- **Non usa la rete,** tranne per cercare una nuova versione (e si può disattivare in Impostazioni) e, solo se lo
  permetti, per inviare segnalazioni di errore.
- L’app funziona sempre senza permessi di amministratore. Solo quando chiedi qualcosa che li richiede, Windows ti chiede prima conferma (vedi [Pulizia come amministratore](#pulizia-come-amministratore)).
- **Non pulisce i dischi di rete,** anche se li analizza. **Sui dischi rimovibili** (per esempio una chiavetta USB) pulisce
  solo se sono NTFS e hanno il Cestino attivo: solo file, sempre nel Cestino e dopo una conferma a parte che nomina il
  disco; nulla arriva selezionato, e lì non agiscono le pulizie con strumenti né quelle da amministratore. Gli altri
  dischi rimovibili vengono analizzati, ma non puliti. Le unità CD e i RAM disk non vengono analizzati.

## 2. Installazione

### Prima di iniziare

- Spacewise è per **Windows 10 (versione 22H2 o successiva) e Windows 11, a 64 bit**.
- Richiede **WebView2** (il motore di pagine di Microsoft). Se non è installato, l’app lo dice e non apre nessuna
  finestra.

### Programma di installazione

Il programma di installazione installa Spacewise **solo per il tuo utente**, in
`C:\Users\usuario\AppData\Local\Programs\Spacewise`. Non chiede permessi di amministratore e non ti lascia scegliere
un’altra cartella.

Finché non c’è la firma a pagamento, Windows può mostrare un avviso di **SmartScreen** («PC protetto da Windows»)
quando apri il programma di installazione. È normale per un programma senza firma a pagamento. Per continuare, clicca su
«Ulteriori informazioni» e poi su «Esegui comunque». Se preferisci controllare prima il download, la
[guida alla firma](signing.en.md) (in inglese) spiega come vederne l’hash (SHA-256).

### Versione portatile

La versione portatile è uno zip che non si installa. Decomprimilo in una cartella tutta sua e vuota e apri
`Spacewise.exe`.

**Puoi metterla in qualsiasi cartella**: il Desktop, Download, `D:\Tools`, una chiavetta USB. La versione portatile non
rifiuta di avviarsi a causa dei permessi della sua cartella o del disco su cui si trova. La sua cartella `data\` riceve
permessi propri ogni volta che è possibile (su un disco FAT32 o exFAT non lo è, quindi resta senza protezione). Ciò che
richiede davvero NTFS è il disco fisso che **analizzi**: un disco fisso in FAT32 o exFAT compare nell’elenco, segnato
«Formato non supportato». Le chiavette USB e i dischi rimovibili si analizzano in qualsiasi formato, ma l’analisi come
amministratore esiste solo su NTFS.

Cosa cambia nella versione portatile:

- **Attività pianificate solo in una cartella tutta sua su un disco fisso.** Con il file `portable`, su un disco fisso
  (non una chiavetta USB né un disco di rete) e in una cartella in cui può scrivere solo il tuo utente, la sezione
  [Pulizia pianificata](#6-pulizia-pianificata) funziona con lo `spacewise-cli.exe` di quella cartella. Se sposti la
  cartella, quelle attività non fanno nulla e Spacewise te lo dice la prossima volta che lo apri.
- **Si aggiorna solo quando confermi.** Se c’è una nuova versione, te lo dice. Quando il rilascio include lo zip
  portatile firmato, «Scarica» lo scarica, ne controlla la firma e sostituisce i programmi alla prossima apertura di
  Spacewise; se la sostituzione fallisce, restano i programmi precedenti. Altrimenti propone «Apri la pagina dei
  download».
- **Non aggiunge la sua cartella al percorso di ricerca delle DLL:** il programma non carica mai librerie da lì.

**Dove conserva i suoi dati.** Dipende da un **file** chiamato `portable` (senza estensione) che deve stare nella stessa
cartella di `Spacewise.exe`:

- **Con il file `portable`:** i dati vanno nella cartella `data` accanto all’`.exe`. Se non può scriverci, oppure `data`
  è un collegamento o un file, l’app non si avvia e lo dice; non passa mai in silenzio all’altra posizione.
- **Senza:** i dati vanno in `C:\Users\usuario\AppData\Local\Spacewise`, come nella versione installata.

**Come aggiornare a mano la versione portatile.** Scarica il nuovo zip dalla pagina dei download, decomprimilo in una
cartella nuova e vuota, copiaci il tuo file `portable` e, se vuoi conservare i tuoi dati, la cartella `data`. Quando hai
verificato che quella nuova funziona, elimina la vecchia cartella.

## 3. Prima analisi e schermata Riepilogo

Quando apri Spacewise vedi a sinistra l’elenco dei **Dischi** (con lo spazio libero di ciascuno), il **Cloud** se usi
Google Drive per computer, e le sezioni **Riepilogo**, **Esplora**, **Pulizia**, **Duplicati**, **Cronologia**,
**Impostazioni** e **Informazioni**. Con la tastiera, ciascuna si apre con Alt e un numero da 1 a 7.

La prima volta, la schermata di benvenuto ti permette di analizzare subito e propone **Fai il tour** e **Leggi la guida**. Il tour ti mostra ogni funzione clic per clic, con un disco di esempio: non legge né tocca il tuo. Questa guida
è anche dentro l’app, senza connessione: clicca su **?** in alto a destra, oppure premi F1, e si apre sull’argomento
della schermata in cui ti trovi. Da lì puoi cercare, rifare il tour o fare solo quello di un argomento.

La finestra ricorda le sue dimensioni e la sua posizione. Se quello schermo non è più collegato, si apre centrata su
quello principale.

1. Scegli un disco.
2. Clicca su **Analizza ora**. Vedi quanto è stato letto e «I più grandi finora». Puoi cliccare su **Annulla analisi**
   in qualsiasi momento; se annulli, non viene salvato nulla e si conserva l’analisi precedente del disco.
3. Quando finisce, il Riepilogo mostra:
   - **Come è usato il disco:** una barra per categoria (Giochi, App, Sistema, Sviluppo, Altro, File temporanei e cache,
     File personali, Cloud, «Sistema e spazio non attribuito» e Libero). **Vedi come tabella** dà lo stesso in forma di
     tabella, con dimensione e quota del disco.
   - **Quanto si potrebbe liberare:** una frase con ciò che si ricrea da sé e un’altra con ciò che conviene controllare
     prima. **Scegli cosa pulire** ti porta a [Pulizia](#5-pulizia).
   - **Nel Cestino:** quanto occupa il Cestino di quel disco, con **Svuota Cestino…**.
   - **Cosa è cambiato:** le cartelle cresciute di più (in rosso, con un più) o che si sono ridotte di più (in verde, con
     un meno) rispetto all’analisi precedente. Clicca su una per vederla sulla mappa. Compare dalla seconda analisi del disco.

L’analisi legge solo nomi e dimensioni: non apre i tuoi file. I file nel cloud (OneDrive, per esempio) che non sono
scaricati contano come 0 byte sul tuo disco e non vengono scaricati.

Una dimensione preceduta da **fino a** è un massimo: una parte la decide lo strumento che pulisce (npm, pnpm, Windows…)
e non si può sapere in anticipo.

### Differenze con Windows

La somma di ciò che è stato analizzato non coincide quasi mai, al byte, con lo spazio che Windows indica come usato, ed è normale:

- **L’analisi somma di più.** Alcuni file condividono lo stesso spazio sul disco: Windows conserva una copia e la mostra
  in più cartelle (comune con i componenti di Windows e alcuni strumenti di sviluppo). Altri stanno nel cloud e occupano
  spazio solo quando li apri. Spacewise somma ogni file dove compare; Windows conta ciò che è davvero usato. Il
  Riepilogo lo dice con la frase «Ciò che è stato analizzato somma … in più di quanto conta Windows».
- **Windows conta di più.** Sono le cartelle di sistema e quelle di altri account che il tuo utente non può aprire, più
  ciò che Windows riserva per sé. Compaiono come **Sistema e spazio non attribuito**.
  [L’analisi come amministratore](#analisi-come-amministratore) include quelle cartelle.

Sul tuo disco non manca né avanza nulla: sono due modi di contare.

### Analisi salvate

Quando un’analisi finisce, Spacewise la salva sul tuo computer, una per disco. La prossima volta che apri l’app, il
Riepilogo di quel disco mostra la sua ultima analisi con la data, ed **Esplora** può aprirne la mappa.

Un’analisi salvata serve per guardare, non per pulire: da allora i file possono essere cambiati. Per pulire, clicca su
**Analizza ora**.

Finché l’app resta aperta, le analisi fatte al suo interno restano in memoria: puoi passare da un disco all’altro e
tornare indietro senza aspettare, e sono ancora valide per pulire. Con dischi enormi, la più vecchia può dover essere
riaperta.

### Analisi come amministratore

La freccia accanto a **Analizza ora** apre **Analizza come amministratore…**. Legge l’indice dei file del disco invece di
andare cartella per cartella, e Windows ti chiede prima conferma. Include anche le cartelle che il tuo utente non può leggere
ed è di solito più veloce. Se l’indice di un disco non si può leggere, Spacewise fa l’analisi normale.

La successiva analisi come amministratore dello stesso disco legge solo ciò che è cambiato dall’ultima, finché Windows
conserva il registro di quei cambiamenti; altrimenti legge di nuovo tutto l’indice.

Mentre legge l’indice di un disco grande, il programma che lavora come amministratore può usare diverse centinaia di MB
di memoria (circa 770 MB con sette milioni di file); li restituisce quando finisce.

Se la cartella in cui si trova Spacewise può essere scritta da altri account del PC (per esempio `D:\Tools` su molti PC,
una cartella condivisa o una chiavetta USB in exFAT), l’opzione viene mostrata disattivata e ne spiega il motivo: da lì
Spacewise non chiede i permessi di amministratore, così nessun altro può sostituire il programma che li riceverebbe.
Sposta Spacewise in una cartella che solo tu puoi modificare, per esempio dentro la tua cartella utente; la versione
installata è già in una.

Se hai Windows Sandbox o i contenitori di Windows, i loro livelli (`C:\ProgramData\Microsoft\Windows\Containers\Layers`
e `BaseImages`) si misurano solo in questo modo. L’analisi normale non vi entra, perché aprirli fa accumulare memoria a
Windows fino al riavvio, e compaiono sotto «Sistema e spazio non attribuito».

### Cloud

Se un disco contiene la cache di Google Drive, il Riepilogo dice quanto occupa e come ridurla. Spacewise non tocca quella
cache. Nelle cartelle di OneDrive che lo permettono, **Libera spazio (resta nel cloud)** lascia il contenuto solo su
internet: i file continuano a comparire e si scaricano quando li apri.

Scegliendo **Google Drive** a sinistra vedi cosa usa su questo PC. La mappa distingue ciò che sommano i file che Google
Drive mostra, ciò che Windows indica come usato (di solito tutto il tuo account Google) e ciò che è scaricato qui.
**Vedi la mappa** mostra le sue cartelle per dimensione, leggendo solo nomi e dimensioni e senza scaricare nulla; da lì
non si può pulire nulla. **Apri in Google** apre nel browser lo spazio del tuo account.

## 4. Esplora

**Esplora** ti permette di vedere, cartella per cartella, cosa occupa più posto. Richiede un’analisi del disco; se ce n’è
solo una salvata, clicca su **Apri la mappa salvata**.

- Scegli tra **Riquadri** e **Anelli**.
- **Un clic seleziona e un doppio clic apre.** Con la tastiera, le frecce spostano la selezione, Spazio seleziona, Invio apre e
  Backspace sale di un livello. Il percorso in alto ti porta a qualsiasi livello precedente.
- Il pannello a destra riguarda ciò che è selezionato: dimensione, percorso, quali categorie ci sono dentro e le sue
  cartelle dalla più grande alla più piccola. Se la cartella ha qualcosa da pulire, c’è **Aggiungi alla pulizia**.
- **Copia percorso**, accanto al percorso, lo copia per incollarlo in Esplora file o in una console.
- Ciò che è troppo piccolo per essere disegnato viene raggruppato come «N elementi piccoli».
- Il lucchetto segna ciò che è protetto: Spacewise non lo tocca.

### Duplicati

**Duplicati** ha una sezione tutta sua nella barra a sinistra. Trova i file con lo stesso contenuto sul disco scelto.
Ogni gruppo si presenta chiuso, con il nome del file, quante copie ci sono e quanto libera; aprilo per vedere dove si
trova ogni copia e seleziona quelle che non ti servono. Non viene toccato nulla finché non scegli e confermi, almeno una
copia resta sempre e ciò che hai scelto va nel Cestino. Richiede un’analisi appena fatta.

## 5. Pulizia

Per pulire serve un’analisi fatta da quando hai aperto l’app. Se non ce n’è, la schermata lo dice e propone **Analizza
ora**.

### Scegliere cosa pulire

Ogni riga è una pulizia, con ciò che succede se la fai e la sua dimensione. Se riguarda più cartelle, puoi aprirla e
lasciarne fuori alcune. Sono divise in gruppi:

- **Si ricrea da sé:** i programmi lo creano di nuovo quando serve. Arriva già selezionato. In **Cartella temporanea dell’utente** resta ciò che è stato creato o modificato nelle ultime 24 ore.
- **Controllalo prima:** potrebbe servirti ancora. Lo selezioni tu.
- **Cestino:** ciò che hai già eliminato e occupa ancora spazio.
- **Richiede amministratore:** si pulisce a parte (vedi [più avanti](#pulizia-come-amministratore)).
- **Da fare a mano:** Spacewise non esegue nulla; ti dà il comando ufficiale con un pulsante **Copia**, oppure **Apri
  Impostazioni** per andare alla schermata di Windows corrispondente.
- **Protette:** vengono solo misurate.

Le pulizie che usano uno strumento (npm, pnpm, uv…) dicono proprio qui se Spacewise lo esegue da solo, perché è
verificato, oppure perché no: serve il tuo permesso (con **Consenti…** nella stessa riga), non è affidabile, un file di
configurazione lo blocca o non è installato. Ciò che non si può fare non ha la casella e non è conteggiato nel totale.

In fondo vedi quante ne hai scelte e quanto sommano. Clicca su **Continua**.

### Controllare e pulire

La schermata **Ecco cosa verrà pulito** mostra l’elenco esatto. Non è ancora stato eliminato nulla.

- In alto, due cifre separate: ciò che **Va nel Cestino** e ciò che sarà **Liberato alla conferma**.
- **Vedi i file** apre l’elenco dei file di una pulizia, per cartella e con una casella di ricerca. Se un file non libera
  nulla, dice perché: protetto, solo nel cloud o condiviso con un’altra cartella. Quando a pulire è uno strumento non c’è
  elenco, perché lo strumento decide ciò che non serve.
- Una pulizia fatta da uno strumento resta fuori, con il motivo, se nella sua cartella c’è qualcosa che hai escluso: lo
  strumento svuota l’intera cartella e non saprebbe risparmiarlo. Se contiene un luogo protetto (una cartella personale
  o del cloud), quella pulizia non viene proposta.
- **Dettagli** mostra come si pulisce, le cartelle e, se usa uno strumento, il **comando esatto**.
- **Rimuovi** lascia fuori una pulizia, e **Torna alla scelta** conserva ciò che avevi selezionato.
- **Simula senza eliminare** controlla tutto senza cambiare nulla.

Il pulsante che pulisce dice cosa sta per succedere, per esempio «Sposta 5,5 GB nel Cestino».

Mentre pulisce vedi l’avanzamento e un elenco di ciò che è fatto, con quanto ha liberato ogni passaggio. **Ferma**
termina subito lo strumento in esecuzione; se si sta spostando una cartella, finisce quella cartella, e il resto non viene avviato.
Se uno strumento resta in attesa perché un altro programma sta usando la sua cache (per esempio uv con altri programmi
uv aperti), Spacewise lo ferma dopo qualche secondo e ti dice che era in uso. Se chiudi la finestra mentre pulisce, Spacewise chiede prima: **Continua la pulizia** o **Interrompi e chiudi**. Una pulizia da amministratore già avviata termina da sola.

Il titolo, i tempi, la barra di avanzamento e **Ferma** restano sempre in alto; scorre solo l’elenco.

Quando pulisce uno strumento, la **vista terminale** mostra il suo comando e ciò che risponde. Se lavora senza scrivere
nulla, dice da quanto tempo è in esecuzione e quanto spazio ha liberato; uv può impiegare diversi minuti. Se lo fermi a
metà, il risultato dice cosa aveva liberato fino a quel momento. Puoi passare a un’altra schermata: un avviso in alto ti
dice come sta andando e ti permette di tornare.

### Il risultato

Quando finisce vedi lo spazio che hai davvero guadagnato, misurato sul disco, e ciò che è nel Cestino, che **occupa ancora
spazio finché non lo svuoti**. Ciò che non si è potuto pulire viene per primo, con il motivo in parole semplici e
**Riprova ciò che non è riuscito**. Se una cartella è stata pulita solo in parte, per esempio perché un programma la
stava usando, lo dice e conta solo ciò che è stato davvero tolto.

### Cestino ed eliminazione definitiva

- Normalmente ciò che pulisce Spacewise va nel Cestino, e da lì si può ripristinare. Ciò che eliminano gli strumenti e le pulizie da amministratore, no.
- **Svuota Cestino…** elimina **tutto** ciò che c’è nel Cestino di **quel disco**, non solo ciò che Spacewise ha
  spostato. Quelli degli altri dischi non vengono toccati. Prima ti dice quanto c’è e poi Windows chiede la conferma
  finale. Se nel frattempo qualcos’altro è arrivato nel Cestino, non elimina nulla e te lo dice.
- Il Cestino di ogni disco ha un limite. Se un singolo elemento da solo non ci sta, non viene eliminato in silenzio:
  resta dov’è. Se ciò che invii in tutto supera il limite, Windows elimina per sempre ciò che non ci sta, senza
  chiedere; per questo la schermata di controllo lo dice prima e propone di eliminarlo per sempre in piena
  consapevolezza o di inviarne meno. Se succede comunque, il risultato dice che è stato eliminato per sempre, non «nel
  Cestino».
- Solo per poche pulizie sicure, **Elimina per sempre, saltando il Cestino** compare dentro **Dettagli**. Chiede di
  confermare nell’app e poi in una finestra di Windows su cui l’app non può cliccare al posto tuo.

### Pulizia come amministratore

Ciò che appartiene a Windows (i suoi file temporanei, i download di Windows Update già installati, le segnalazioni di
errore, l’installazione precedente…) sta sotto **Richiede amministratore**, mai selezionato per te.

1. Seleziona ciò che vuoi e clicca su **Pulisci come amministratore…**. Ognuna di queste pulizie viene eseguita per
   intero: non si possono escludere cartelle.
2. Conferma l’elenco. **Nulla di questo va nel Cestino**: non si può annullare. Gli elementi più delicati
   (l’ibernazione e l’archivio dei componenti di Windows) chiedono anche di spuntare una casella, e si fanno con lo
   strumento ufficiale di Windows.
3. Windows mostra il suo avviso per `spacewise-helper.exe`, un piccolo programma che sta accanto all’app. Finché non c’è
   la firma a pagamento dice «Autore sconosciuto». Se rispondi di no, non viene fatto nulla.

Questo piccolo programma si chiude da solo quando ha finito, o dopo un minuto senza lavoro: non resta nessun servizio né attività con
permessi di amministratore. Se l’avviso di Windows ti fa digitare la password di **un altro** account, l’azione non viene eseguita: il programma risponde solo all’account che ha aperto Spacewise.

### Strumenti esterni e permessi

Alcune pulizie usano un programma ufficiale (per esempio npm, pip o uv). Spacewise lo esegue con argomenti fissi, senza
passare da una shell, e prima lo **verifica** (firma e versione):

- **Strumento verificato:** viene eseguito normalmente.
- **Serve il tuo permesso:** il programma sembra genuino ma non è una versione che l’app conosce. La pulizia resta
  esclusa finché non clicchi su **Consenti…** e confermi nella finestra di Windows. Il permesso vale solo per quel file
  preciso e puoi rimuoverlo in **Impostazioni → Cosa viene pulito → Strumenti consentiti**.
- **Non attendibile o non verificato:** non viene mai eseguito. Succede se la firma non è valida, l’editore non è quello
  atteso, o i file non corrispondono alla versione nota.

Tre casi che vale la pena capire:

- **`cargo-cache` installato con `cargo install`** chiede sempre il permesso. È normale: viene compilato sulla tua
  macchina, senza una firma né un hash pubblicato che Spacewise possa conoscere in anticipo. Nelle pulizie pianificate,
  che si eseguono senza nessuno davanti, viene saltato.
- **Shim di Corepack.** Se `pnpm` o `yarn` sono wrapper (shim) installati da corepack, Spacewise non avvia corepack:
  cerca il pacchetto vero nella cache di corepack e verifica quello.
- **Revoca non controllata.** La firma sembra valida, ma Spacewise non ha potuto sapere se il certificato fosse stato
  revocato (guarda solo la cache locale di Windows, senza connettersi). Anche in quel caso chiede il tuo permesso.

### Cronologia

**Cronologia** mostra come si è riempito il disco e ogni pulizia. Un grafico in alto, con una colonna per pulizia, distingue ciò che è già libero
(verde) da ciò che è andato nel Cestino (blu): scegline una per aprirla. Dentro, ogni cosa ha la sua barra, la più grande per prima, con ciò che
è stato pulito, ciò che no e perché. Ogni barra si apre per mostrare i suoi percorsi. Le cartelle cresciute o ridotte
sono nel [Riepilogo](#3-prima-analisi-e-schermata-riepilogo).

**Esporta il registro…** salva tutto il registro in un file.

Ciò che Spacewise ha spostato nel Cestino si ripristina come qualsiasi file eliminato: clicca su **Apri il Cestino**,
trova l’elemento e scegli «Ripristina». Se l’hai già svuotato, non è possibile. Il registro è nella tua cartella dei dati
(`<data>\operations\`, vedi [la riga di comando](#9-la-riga-di-comando-spacewise-cli)) e ruota a 10 MB, con al massimo 5
file.

## 6. Pulizia pianificata

Si trova in **Pulizia**, dietro il pulsante **Pianifica…**. **Spacewise non resta aperto:** Windows esegue la pulizia
all’ora scelta, solo come tuo utente e senza permessi di amministratore. Richiede la versione installata, oppure quella
portatile alle condizioni spiegate in [Versione portatile](#versione-portatile).

Un’attività riguarda il disco scelto. Clicca su **Nuova attività** e scegli:

- la **Frequenza** (**Ogni giorno** o **Giorni scelti**) e l’**Ora**;
- la **Modalità**: **Analizza e avvisa soltanto** (non sposta nulla) o **Pulisci** (manda i file nel Cestino; ciò che pulisce uno strumento non ci passa).
  Quando salvi un’attività che pulisce, Windows ti chiede di confermarla in una finestra separata, ogni volta che la
  salvi;
- **Cosa può pulire**, tra gli elementi sicuri. Devi aver analizzato prima il disco. Gli elementi che usano uno
  strumento esterno vengono eseguiti solo se in quel momento è verificato.

Quando la salvi, l’attività **approva ciò che l’anteprima mostra in quel momento**. Quando viene eseguita pulisce solo
quello: tutto ciò che è nuovo o in un’altra cartella viene saltato e segnalato. Con **Modifica** ed **Elimina** puoi cambiare o togliere un’attività.

**Se sta per spostare troppo.** Una pulizia che sta per spostare molto più del solito viene saltata. Sotto **Regola**
scegli fino a quante **volte la quantità abituale** si può arrivare, il **minimo in GB** e con quante **pulizie confrontare**.
Viene saltata solo se accadono entrambe le cose: supera quel numero di volte e supera anche il minimo.

**Ultimo risultato.** Ogni attività mostra la sua **Ultima esecuzione**, con quanto è stato spostato nel Cestino o si
sarebbe potuto liberare, e il motivo se non è stata eseguita. Se una cartella era in uso ed è stata pulita solo in
parte, conta ciò che è stato davvero spostato. Quando apri l’app, un avviso mostra il risultato che non hai ancora
visto.

## 7. Impostazioni

Tutto sta in un’unica schermata. I link a sinistra ti portano a ciascun gruppo.

**Generali**

- **Lingua:** Español, English, Português (Brasile), Français o Italiano. La prima volta usa quella di Windows, o l’inglese se non è nell’elenco.
- **Tema:** Sistema (quello predefinito, segue la modalità chiara o scura di Windows), Chiaro o Scuro.
- **Colore di risalto:** quello dei link, di ciò che è selezionato e del tono dell’intera finestra. Può essere il verde di Spacewise o quello che hai in Windows.
- **Sfondo della finestra:** **Tinta unita**, **Mica** o **Acrilico**. Mica prende i colori dello sfondo del desktop e Acrilico mostra una sfocatura di ciò che sta dietro, nella barra laterale e nella barra del titolo; il contenuto resta su uno sfondo
  semplice, così si legge bene. Richiedono Windows 11 22H2 e gli effetti di trasparenza di Windows attivi; altrimenti
  resta la tinta unita e l’app ne spiega il motivo.
- **Motivi oltre al colore:** aggiunge strisce e puntini alle barre e alla mappa, così puoi distinguerle senza dipendere
  dal colore. Con un tema a contrasto elevato di Windows sono sempre attivi.

**Cosa viene pulito**

- **Cartelle da non toccare:** vengono misurate, ma Spacewise non suggerisce mai di pulirle né le elimina.
- **Strumenti consentiti:** i programmi a cui hai dato il permesso, con **Rimuovi il permesso**.
- **Pulizia pianificata:** un link alla sua schermata, in Pulizia.

I progetti e le cartelle di Steam vengono rilevati da soli. Se Steam o i tuoi strumenti di sviluppo sono installati e la
loro cartella non si trova, **Pulizia** lo dice con un pulsante **Scegli cartella**.

**Privacy**

- **Invia segnalazioni di errore:** **Chiedi**, **Sempre** o **Mai**, e cosa viene inviato. Vedi
  [Privacy](privacy.en.md#error-reports) (in inglese).
- **Cerca aggiornamenti all’apertura dell’app:** vedi [Aggiornamenti](#8-aggiornamenti).

**Avanzate**

- **Dimensione mostrata:** «Su disco» (quanto occupa davvero) o «Logica» (la somma dei byte di ogni file).
- **Modalità esperto:** ti permette di mandare nel Cestino, da Esplora, cartelle personali che normalmente sono protette
  (Documenti, Immagini, Download…). Ogni volta viene chiesta di nuovo conferma, e la modalità si disattiva quando l’app si chiude.
- **Analisi salvate:** quante ce ne sono e quanto occupano, con **Elimina le analisi…**. Non tocca nulla sui tuoi dischi.
- **Elimina i dati locali…:** elimina le preferenze, le cartelle da non toccare, i permessi, le analisi salvate, la
  cronologia e il registro delle operazioni. Rimuove anche le attività pianificate di Spacewise in Windows; la versione
  portatile, solo quelle che eseguono quella stessa copia. **Non elimina** ciò che hai già mandato nel Cestino e non
  disinstalla il programma.

## 8. Aggiornamenti

In Impostazioni, «Cerca aggiornamenti all’apertura dell’app» è attivo o disattivo come preferisci, e **Controlla ora**
controlla subito. Quando è disattivato, l’app non cerca nulla da sola. **Non viene mai installato nulla senza la tua
conferma:** se c’è una nuova versione vedi le novità e scegli **Installa** o **Non ora**. Ogni aggiornamento è firmato e
l’app rifiuta quelli che non corrispondono.

La versione portatile può scaricare quella nuova e applicarla alla prossima apertura di Spacewise, anche in questo caso
solo se confermi (vedi [Versione portatile](#versione-portatile)).

## 9. La riga di comando (spacewise-cli)

`spacewise-cli.exe` è la versione da console del motore. È per chi vuole usarla da uno script o da una finestra di
PowerShell; altrimenti puoi ignorarla.

**Come avviarlo.** È un programma del sottosistema `windows`, quindi da `cmd.exe` o PowerShell **non aspetta e non stampa
in modo affidabile**. Da una console, avvialo così:

```bat
start /wait spacewise-cli.exe <subcommand>
```

Scrivi `spacewise-cli --help` (oppure `spacewise-cli <command> --help`) per vedere l’aiuto.

| Comando | Cosa fa |
| --- | --- |
| `spacewise-cli scan C:` | Analizza un disco o una cartella, in sola lettura. Scrive un rapporto JSON. `--top 10` cambia quanti elementi grandi elenca (20 per impostazione predefinita). |
| `spacewise-cli plan C:` | Analizza e salva un piano di pulizia con i candidati sicuri. Restituisce un id del piano. |
| `spacewise-cli clean <plan-id>` | Esegue quel piano salvato (nel Cestino). Con `--dry-run` conta soltanto ciò che farebbe, senza toccare nulla. |
| `spacewise-cli clean --task <id>` | Esegue un’attività pianificata. È ciò che avvia Windows; normalmente non lo usi. |
| `spacewise-cli bench <drive>` | Misura un’analisi completa, in sola lettura. **Stampa il risultato come JSON** quando è collegato alla console. |
| `spacewise-cli wait-idle` | Aspetta finché non è in esecuzione nessun altro `spacewise-cli` (`--timeout <seconds>`, 60 per impostazione predefinita; `--kill-on-timeout` termina quei processi quando scade il tempo). Lo usa il programma di installazione. |
| `spacewise-cli tasks remove-all` | Elimina le attività pianificate di questa copia di Spacewise (quelle di una copia portatile restano). Lo usa il programma di disinstallazione. Solo versione installata: quella portatile lo rifiuta. |
| `spacewise-cli data clear --yes` | Elimina ciò che l’app conserva (impostazioni, cronologia, registro e analisi). Lo usa il programma di disinstallazione quando spunti la casella per eliminare i dati. Solo versione installata: quella portatile lo rifiuta. |

Esempio di pulizia manuale, prima simulata:

```powershell
spacewise-cli plan C:
spacewise-cli clean <plan-id> --dry-run
spacewise-cli clean <plan-id>
```

Codici di uscita: 0 tutto bene, 1 errore, 2 uso errato (non è stato toccato nulla), 5 è in corso un’altra pulizia.

`wait-idle` usa codici diversi: **0** si è liberato (non è stato necessario terminare nulla), **3** il tempo è scaduto e
i processi che lo tenevano sono stati terminati, **4** il tempo è scaduto e non è stato possibile liberarlo (il
programma di installazione interrompe l’aggiornamento con un messaggio).

Il registro dei problemi della CLI è in `<data>\logs\spacewise-cli.log`, dove `<data>` è
`C:\Users\usuario\AppData\Local\Spacewise` (installata, o portatile senza un file `portable`) oppure la cartella `data`
accanto al programma (portatile con un file `portable`). Le operazioni di pulizia sono registrate in
`<data>\operations\`.

## 10. Privacy, problemi e segnalazioni

**Privacy.** Nessuna telemetria. Le uniche cose che lasciano il tuo computer sono il controllo degli aggiornamenti, che
si può disattivare, e una segnalazione di errore se la consenti. Tutto il resto resta sul tuo PC. Dettagli in
[Privacy](privacy.en.md) (in inglese).

**Se Spacewise ha un errore grave**, la prossima volta che lo apri (o subito, se è ancora aperto) un avviso te lo dice e chiede se
inviare l’errore perché possa essere corretto: **Non inviare mai**, **Solo questa volta** o **Invia sempre**. **Vedi tutto
ciò che viene inviato** mostra il testo esatto. Non include percorsi, nomi di file né chi sei, ed è pubblicato sulla
pagina di Spacewise su GitHub. Chiudere l’avviso senza scegliere non invia nulla.

**Risoluzione dei problemi**

- **L’antivirus si lamenta o blocca qualcosa.** Spacewise sposta file e usa un programma di installazione senza firma a
  pagamento, e alcuni antivirus se ne insospettiscono. Controlla l’hash del tuo download con la
  [guida alla firma](signing.en.md) (in inglese) e, se corrisponde, aggiungi la cartella del programma alle eccezioni
  dell’antivirus.
- **Avvisi sul cloud.** I file di OneDrive o di altri servizi cloud che non sono scaricati contano come 0 byte locali, e
  Spacewise non li tocca né li scarica. Liberare spazio da quei file si fa dal programma del cloud stesso.
- **La versione portatile non si avvia.** Quasi sempre è perché non può scrivere nella sua cartella `data`. Spostala in
  una cartella del tuo profilo, come `C:\Users\usuario\Apps\Spacewise`.
- **«È in corso un’altra pulizia.»** Può essere eseguita una sola pulizia alla volta; aspetta che finisca.

**Segnalare un errore o suggerire un’idea.** In **Informazioni**, **Segnala un problema** e **Suggerisci un’idea**
aprono GitHub con il modulo già iniziato; serve un account. Puoi anche aprire una issue a mano in [GitHub Issues di
`ZahiriNatZuke/spacewise`](https://github.com/ZahiriNatZuke/spacewise/issues). Di’ cosa stavi facendo, cosa ti
aspettavi e cosa è successo, senza percorsi né dati personali. Se il problema riguarda la **sicurezza**, non
pubblicarlo: usa i GitHub Security Advisories come spiega [SECURITY.md](../SECURITY.md).
