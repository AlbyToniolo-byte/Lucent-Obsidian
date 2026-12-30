# Novità di Lucent Obsidian

Ogni sezione `## <versione>` è mostrata nell'app (Impostazioni › Info) al primo avvio dopo l'aggiornamento a quella versione. Una voce per riga, con il trattino.

## 3.0.53
- Lucent non dovrebbe più chiudersi all’improvviso mentre suona la musica: leggeva lo stato del lettore nell’istante in cui Windows lo sostituiva.
- Un video in pausa nel browser non prende più il posto della musica quando la metti in pausa o tra un brano e l’altro.
- Un errore in un’operazione secondaria non fa più ricomparire la barra di Windows sopra quella di Lucent, e non lascia una finestra senza animazioni.
- Cambiando più volte la modalità della barra di Windows resta un solo processo di controllo, non uno per ogni cambio.
- Una periferica Bluetooth che non conosce la propria carica non risulta più al 100%.
- Gli avvisi sui limiti delle IA arrivano una volta per periodo, anche se il servizio comunica ogni volta un orario di azzeramento leggermente diverso.
- Un clic vicino al bordo superiore o inferiore di un’icona apre l’app. Trascinando da lì si sposta ancora la barra.
- I programmi acquistati su Steam (Blender, Aseprite, Krita e altri) non contano più come giochi e non nascondono la barra.
- La distanza dal bordo vale anche per la barra a sinistra o a destra. Prima era fissa a 23 px, ora segue l’impostazione (10 px se non l’hai cambiata).
- Le anteprime non restano aperte quando il cursore esce in fretta dalla barra, e i nomi non vengono più tagliati con la scala al 125 %.

## 3.0.52
- La barra calcola l’ordine dei widget quando cambia la disposizione e lo riutilizza nei fotogrammi successivi.
- Lucent evita di riconvertire in testo l’elenco delle app e le impostazioni per controllare se sono cambiati.
- I widget condividono le richieste di dati e la barra evita di ricopiare i preferiti di Start a ogni aggiornamento delle app.

## 3.0.51
- Quando cambia solo lo sfondo, barra e pannelli riutilizzano testi e forme già pronti sulla scheda grafica.
- I menu si ridisegnano anche se cambia solo l’ordine dei livelli. I pannelli riprovano dopo un fotogramma saltato.
- Passando a un altro monitor non compare più, per un istante, un pezzo della barra a metà schermo. Succedeva andando verso un monitor con una scala maggiore.

## 3.0.50
- Lucent Stage: il brano a tutto schermo, con il video musicale (muto, l’audio resta quello del lettore), le parole mentre vengono cantate, l’orologio di vetro da spostare e allungare, i brani precedenti e successivi. Si apre con il pulsante a due frecce nel riquadro della musica e nel lettore staccato grande; Esc lo chiude. Barra, notch e finestre mobili gli lasciano lo schermo.
- Impostazioni › Musica: Lucent Stage può stare dietro le icone del desktop mentre suona la musica. È spento finché non lo attivi.
- Testi delle canzoni: oltre a lrclib.net vengono chiesti ad altri servizi gratuiti, quindi ci sono per più brani e spesso si illuminano parola per parola nella barra, nella notch e nel lettore staccato. A questi servizi vengono inviati artista, titolo, album e durata, solo se «Mostra il testo» è attivo o mentre Stage è aperto.
- Un brano saltato non fa più sparire il testo di quello in corso, e un testo non trovato al primo tentativo viene chiesto di nuovo.
- Un’app Python (.pyw) fissata si apre di nuovo con un clic: prima il pin ricordava solo l’interprete e non succedeva nulla.
- Il registro degli arresti distingue un crash da una chiusura normale, e Lucent si accorge del risveglio anche sui portatili con Modern Standby.

## 3.0.49
- Testi delle canzoni: le parole si illuminano mentre vengono cantate, nel widget Musica largo, nel notch e nel lettore staccato. Succede con i brani di cui LRCLIB conosce i tempi delle singole parole; gli altri si vedono come prima.

## 3.0.47
- Dopo aver bloccato il PC con Win+L, il primo tocco del tasto Windows apre di nuovo il menu Lucent. Prima apriva Start di Windows, e fino ad allora anche Alt+Tab restava quello di Windows.
- Se il file dei dati è danneggiato e non si può più leggere, Lucent lo mette da parte, riparte con uno nuovo e ti avvisa. Prima non si avviava più, senza alcun messaggio.
- La barra si nasconde prima di essere chiusa o ricreata, come già le Impostazioni, per evitare che lo schermo diventi nero per un attimo.

## 3.0.45
- La barra e i pannelli usano meno memoria grafica per il vetro e saltano la sfocatura quando non serve.
- Ai bordi del monitor la luminosità del vetro segue solo la parte visibile. Cambiando pannello non resta lo sfondo precedente in attesa della nuova cattura.

## 3.0.44
- Widget Wi-Fi: se la rete a cui sei collegato non ha accesso a Internet compaiono un «!» e le tacche ambra, con la scritta «Nessuna connessione a Internet» sul widget, al passaggio del mouse e nell’elenco delle reti.
- Batterie dei dispositivi: un mouse Bluetooth mostra la carica indicata da Windows. Prima i modelli generici potevano comparire due volte, con un secondo valore letto direttamente dal mouse e diverso da quello di Windows.
- Con una macchina virtuale in primo piano (VMware, VirtualBox, Hyper-V) il tasto Windows apre di nuovo il menu Lucent con la barra, non il menu Start di Windows. Anche Win+numero e Alt+Tab tornano a Lucent.

## 3.0.43
- Il meteo viene chiesto a Open-Meteo solo quando un widget Meteo è sullo schermo; prima partiva anche senza, bastava un altro widget online. Quando il widget compare mostra subito l’ultimo meteo noto, poi lo aggiorna al massimo ogni 30 minuti.

## 3.0.42
- Passando a un altro monitor, la barra scivola via dal primo schermo e poi entra nel secondo, con l’animazione scelta per «Nascondi automaticamente». Prima compariva di colpo.
- Quando la barra nascosta ricompare, l’animazione parte dall’inizio e il primo passo non è più uno scatto sugli schermi veloci.

## 3.0.41
- Passando a un altro monitor, la barra mostra subito lo sfondo di quello schermo: se prima era nascosta potevano volerci circa 2 secondi, ora circa un decimo di secondo. La barra si sposta già pronta invece di essere ricreata.

## 3.0.40
- Chat IA: rispondono anche i modelli che girano su questo PC. Se llama.cpp, Ollama o LM Studio sono accesi (sulla loro porta predefinita), i loro modelli compaiono in fondo all’elenco delle IA; quello che scrivi resta sul PC, finché non passi a un’IA online: quella riceve tutta la conversazione.
- Chat IA: a un modello locale grande (da 14 miliardi di parametri, per esempio Qwen 35B) si può chiedere di cambiare le impostazioni di Lucent: «metti la barra in alto». Ogni modifica si annulla con un clic sotto la risposta. Diritti di amministratore, account e barra di Windows restano fuori.

## 3.0.39
- «Riserva spazio» non rimescola più le icone del desktop all’avvio, al cambio di impostazione e alla chiusura di Lucent.
- Pomodoro e timer rapido finiscono in orario anche con la barra nascosta. Dietro un’app a schermo intero l’avviso arriva appena la chiudi.
- Un widget trascinato fuori dalla barra, o un notch portato via, segue subito il cursore.
- Menu Lucent: una cartella con più di 12 app si scorre con la rotellina, prima le altre non si vedevano.
- Icone nascoste: non sfarfallano più quando cambiano, e dopo un riavvio di Lucent tengono i clic e il loro menu.
- Uso IA: il limite settimanale di ChatGPT non è più chiamato «5h» e Claude mostra i limiti settimanali dei singoli modelli. La riga Opus compare solo se il piano ha quel limite.
- Un’app dello Store chiusa durante una chiamata non risulta più al microfono.
- Il brano di un lettore chiuso non resta più nel lettore di Lucent quando un’altra app ha una sessione senza titolo.
- La ricerca trova i programmi come «Revo Uninstaller» e «HiBit Uninstaller».
- Impostazioni: la voce scelta nella barra laterale si illumina subito.

## 3.0.38
- Nuovo widget «Chat IA» (categoria IA): una conversazione con Claude, ChatGPT, Antigravity, Gemini, GLM, Gemma, Nemotron o DeepSeek. Si può cambiare IA tra un messaggio e l’altro: quella nuova vede tutto ciò che è stato detto prima.
- Claude, ChatGPT e Antigravity rispondono con il tuo account, tramite i loro programmi ufficiali. Le altre IA chiedono una chiave, che si incolla nella chat e si toglie da Impostazioni › Account. Le IA rispondono soltanto: non aprono file e non eseguono comandi.

## 3.0.37
- Widget Cartella, «Aggiungi app»: una ricerca senza risultati dice «Nessuna app corrispondente» invece di restare su «Caricamento».
- Widget Cartella: un clic sul campo di ricerca non aggiunge né toglie più l’app della riga che scorre lì sotto.

## 3.0.36
- Chiudere le Impostazioni di Windows (per esempio aperte dal widget batteria dei dispositivi) o un’altra finestra con la X non dovrebbe più bloccare lo schermo e farlo diventare nero: un clic sulla parte sinistra della X veniva scambiato per «riduci a icona» e l’animazione di Lucent interferiva con la chiusura.

## 3.0.35
- Il notch chiuso è largo quanto quello che mostra, sempre al centro dello schermo: niente più spazio vuoto accanto al brano. Si allarga da solo per testi, volume, chiamate, notifiche e batteria.

## 3.0.34
- Notch: OBS da solo sul microfono (per esempio per i filtri della voce) non conta più come chiamata. Il tempo e il pulsante per silenziare compaiono solo quando anche un’altra app usa il microfono.

## 3.0.33
- Il widget «In riproduzione» staccato dalla barra resta visibile anche quando non c’è musica, con «Nessuna riproduzione»: prima spariva e tornava solo con il brano successivo.
- Il lettore staccato è nero come il notch, con ogni tema. Quello grande tiene la copertina sfocata.

## 3.0.32
- Notch dinamico a pagine: un widget lasciato sul notch diventa una pagina accanto alle altre; le pagine si riordinano trascinandole e il clic destro rimanda sul dock quella sotto il cursore. Le notifiche sono una pagina del notch.
- Notch chiuso: brano precedente, play/pausa e successivo, notifiche non lette, batteria e, durante una chiamata, il tempo con un clic per silenziare il microfono. Con i testi attivi mostra la riga cantata.
- Notch aperto: schede Widget e Mensola, il volume di ogni app e il pulsante Impostazioni. La rotellina regola il volume del lettore; nei campi di testo di una pagina si può scrivere.
- Con una macchina virtuale in primo piano (VMware, VirtualBox, Hyper-V) il tasto Windows, Win+numero e Alt+Tab vanno solo alla VM: non si aprono più insieme lo Start della VM e il menu Lucent con la sua barra.
- Microfono: le app che lo usano sono lette dalle sessioni di registrazione attive, così un’app chiusa non resta più «in uso». Il silenziamento raggiunge anche ogni app in ascolto (alcuni microfoni USB ignoravano l’interruttore di Windows) e viene tolto quando Lucent si chiude.
- Con «Mostra la barra negli screenshot» attivo (Impostazioni › Aspetto, temi in vetro), Stamp, Win+Maiusc+S e lo Strumento di cattura includono la barra nella foto, con il vetro fermo sull’ultima immagine.

## 3.0.31
- Chiudere le Impostazioni (o un altro pannello di Lucent) non blocca più lo schermo e non lo fa diventare nero per un secondo: la finestra sparisce prima di essere distrutta, così Windows non va più in crash.

## 3.0.30
- Nuova opzione «Vetro pulito» (Impostazioni › Aspetto): sfondo nitido al centro della barra, rifrazione solo sul bordo, niente riflessi, barra che non si gonfia e icone che seguono il cursore senza ritardo. Da spenta, l’aspetto resta quello di prima.
- La barra reagisce prima quando ci arrivi sopra con il mouse.
- Con la barra a sinistra o a destra i widget sono disegnati per il verticale: icona sopra e valore sotto, tutti della stessa larghezza, senza testi tagliati. Un widget in misura 2x1 o 3x1 è più alto della 1x1: icona più grande, valore e nome del widget. Il calendario mostra anche il titolo del prossimo evento, l’orologio ha l’ora più grande, Wi-Fi e microfono mostrano il nome della rete o l’app che registra, gli interruttori rapidi uno per riga con il nome.
- Batteria del PC e dei dispositivi Bluetooth: un anello di carica con il disegno del dispositivo al centro, nei colori della carica. Nella misura 1x1 al centro dell’anello c’è il livello di carica, senza il simbolo % e nel colore dell’anello, nella 2x1 il disegno. Anche la batteria del PC ora cambia colore.
- Calendario, orologi, giornata, musica, GitHub e altri widget usano più altezza quando c’è spazio. Se la colonna non entra nello schermo si compattano.
- Icone nascoste: se un’icona non risponde al clic (Sicurezza di Windows, NVIDIA, Focusrite) si apre la sua app.
- Icone nascoste: il clic funziona anche sulle app avviate prima di Lucent che non avevano ancora annunciato la loro icona.
- Un’app fissata di cui non si riesce a leggere il programma non compare più con una seconda icona quando è aperta.
- «Visibile nelle catture»: la barra di Windows non resta più impressa nel vetro.
- Il dock continua ad aggiornarsi durante le animazioni delle finestre diverse dal Genio.
- Impostazioni › Info: il collegamento GitHub apre il repository di questa versione. Tolti Ko-fi e il server Discord del progetto originale, anche dal menu Lucent e dal widget «Link di Lucent». Tolto anche l’elenco di chi aveva segnalato errori al progetto originale.

## 3.0.29
- Nel widget Volume compatto le percentuali a una o due cifre sono più grandi, senza spostare gli altri widget.

## 3.0.28
- Menu delle app nel dock: «Apri percorso file» e, per i browser, l’apertura con un altro profilo o con uno nuovo.
- «Termina attività» chiede conferma. Il clic centrale su un’app ne chiude le finestre normalmente, così puoi salvare il lavoro.
- La ricerca trova anche le finestre aperte dal titolo. Scrivi «kill» per vedere le app che non rispondono e terminarle con una conferma.
- Nel menu Lucent un nuovo pulsante apre gli strumenti di Windows (Win+X), compreso «Disconnetti».
- Trascina un file sull’icona di un’app per aprirlo con quella app.
- La Live Island avvisa per un momento quando colleghi o rimuovi un’unità USB e quando cambia il brano. Resta in silenzio con Non disturbare e a schermo intero.
- Widget Immagine: puoi usare un’immagine da un link.
- Meteo: cambi città direttamente dal riquadro.
- Unità USB: il widget può nascondersi quando non c’è nessuna unità collegata.
- La dimensione dei widget si cambia anche con il clic destro.
- I menu più alti dello spazio sopra il dock si vedono per intero.
- La moschea o la città scelta nel riquadro Preghiera non torna più a quella di prima.

## 3.0.27
- Se Lucent parte mentre il driver grafico si aggiorna, torna da solo sulla scheda grafica appena è di nuovo disponibile, mai durante un gioco.
- Le notifiche restano ferme quando la barra a scomparsa scorre.
- Il tempo del brano segue il cursore mentre trascini la barra di avanzamento.
- Le icone nascoste rispondono al clic anche con CompactGUI, Telegram, Nextcloud, Tailscale e altre app, con un doppio clic quando serve.

## 3.0.26
- La Live Island avvisa quando è disponibile una nuova versione di Lucent, anche senza musica. Fai clic sull’avviso per aprire Info e scegliere se aggiornare.

## 3.0.25
- Il vetro aggiorna sfondo e contrasto insieme quando cambi finestra o sfondo, anche durante la minimizzazione.
- Avvio più rapido grazie al calcolo semplificato dei bordi e delle ombre del vetro.

## 3.0.24
- Il dock si apre più rapidamente, soprattutto con una GIF sul pulsante Start.
- Il vetro liquido segue più rapidamente i cambi di luminosità e aggiorna lo sfondo fino a 60 volte al secondo (15 in modalità risparmio).

## 3.0.23
- Un clic destro sulla barra di ricerca cancella il testo e lascia intatta la cronologia.

## 3.0.22
- La ricerca riprende il focus della tastiera anche quando il dock è già in primo piano, evitando il suono di Windows mentre scrivi o cancelli testo.

## 3.0.21
- Correzioni da upstream 3.0.18–3.0.20: Alt+F4 su un dock non chiude più Lucent; AltGr scrive il suo carattere nei campi di testo.
- I dock tornano al loro posto dopo Desktop remoto, uno sblocco o un cambio di schermo.
- Meno memoria usata con le grafiche AMD integrate; calendario sul desktop senza crash e widget del desktop dentro l’area di lavoro.
- Icone della tray più nitide e icone nascoste più affidabili mentre un programma si avvia.

## 3.0.20
- Apri la ricerca per ritrovare le ultime sei app, i file e le cartelle aperti. Con «Cancella» azzeri la cronologia locale e le preferenze apprese.
- Digita una lettera per vedere per primo il risultato che apri più spesso con quell’iniziale, anche quando di solito scrivi più lettere.

## 3.0.19
- Nel pannello Volume attiva Audio multi-output per ascoltare lo stesso audio su più cuffie. Puoi regolare il volume generale, il livello di ogni uscita e il ritardo delle uscite secondarie fino a 500 ms.
- La duplicazione si disattiva se cambi l’uscita principale o scolleghi l’ultima uscita secondaria.

## 3.0.18
- Da upstream 3.0.17: widget Antigravity (quote di 5 ore e settimanali dalla CLI agy) e pulsanti « Accedi con… » per Claude, ChatGPT, Gemini e Antigravity.
- Notch dinamico: un widget lasciato in alto al centro dello schermo resta appeso lì (anche il lettore musicale).
- Widget sul desktop; la barra di avanzamento della musica si trascina tenendo premuto.
- Le impostazioni del vecchio Lucent 2.x non possono più sostituire quelle di Obsidian all'avvio.

## 3.0.17
- Il widget ChatGPT richiede a Codex il rinnovo dell'accesso quando il token scade.

## 3.0.16
- Da upstream 3.0.11–3.0.16: « Esegui come amministratore » e « Termina attività » sulle app del dock, app fissate trascinando file e cartelle sul dock.
- Icone nascoste e spegnimento del menu Lucent in menu di vetro; la lista Wi-Fi si aggiorna da sola.
- Scelta della GPU, altezza del dock regolabile al pixel, icone ferme sotto il cursore, trasparenza delle app ridotte a icona.
- Ambiance Musique sfuma da una copertina all'altra; testi da Spotifast; i testi sfumano in pausa.
- Scorciatoie Ctrl su ogni layout di tastiera e modifica per parole nei campi di testo.
- Nuove lingue: ucraino e polacco.

## 3.0.15
- Scrivere nella ricerca non fa più il suono di sistema a ogni lettera.

## 3.0.14
- Dopo ogni aggiornamento Impostazioni si apre una volta su queste novità.
- Nel menu Lucent « /Documents » (e Desktop, Download, Immagini…) trova la cartella stessa, non solo quello che contiene.

## 3.0.13
- Menu Lucent: l'ordine delle opzioni in basso si sceglie in Impostazioni › Menu Lucent trascinando i riquadri (2 colonne come nel menu, maniglia e posto d'arrivo evidenziato); il clic mostra o nasconde l'opzione.

## 3.0.12
- Menu Lucent: il clic destro su un'app apre il menu a tendina in vetro (fissa/rimuovi, aggiungi al dock, esegui come amministratore, apri percorso, disinstalla).
- Il colore del riquadro si sceglie dalla voce « Colore del riquadro » dello stesso menu.

## 3.0.11
- Il dock non sparisce più cambiando materiale.
- Il vetro live parte subito anche con l'auto-nascondi (prima a volte restava piatto sopra le finestre).
- « Visibile nelle catture » rifà la foto dello sfondo a ogni ricomparsa.
- La copia del profilo non porta più un WAL grezzo (impostazioni che tornavano indietro).

## 3.0.10
- Impostazioni del vetro liquido ridisegnate (prima il materiale, poi gli stili, sezione avanzata).
- Il dock non può più restare fuori dallo schermo; ricerca e menu usano il vetro del dock.
- Da upstream 3.0.9–3.0.10: zone di preghiera JAKIM, widget Wi-Fi, azioni di Start e dock col clic destro.

## 3.0.8
- La riscrittura nativa di Lucent diventa la versione principale e sostituisce Lucent 2.x (lo disinstalla e ne riprende le impostazioni).
