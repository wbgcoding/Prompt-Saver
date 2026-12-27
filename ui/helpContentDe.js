// In-app help articles, German. Assembled with the other language in ui/help.js.

export const HELP_DE = [
  {
    id: "quickstart",
    section: "basics",
    title: "Schnellstart",
    whatItIs: "Einen Prompt als Kachel speichern, die Kachel anklicken, um ihn zu kopieren, und überall einfügen.",
    howTo: [
      "Text ins Feld unten tippen oder einfügen, Strg+Enter (oder „Speichern“) drücken und einen Namen vergeben: es wird eine Kachel.",
      "Eine Kachel anklicken kopiert ihren Text; dann in einer beliebigen App einfügen.",
      "Rechtsklick auf eine Kachel: umbenennen, umfärben oder löschen.",
      "Eine Kachel ziehen verschiebt sie; auf einem Ansichts-Tab oben abgelegt wird sie dort einsortiert.",
      "Der Bibliothek-Button {icon:library} öffnet die Bibliothek: alle Prompts suchen und filtern.",
      "Das Zahnrad öffnet die Einstellungen; alles Optionale liegt im Expertenmenü.",
    ],
    whatHappens:
      "Drei Beispielkacheln sind beim ersten Start da (eine E-Mail mit Platzhaltern, ein Bild, eine Markdown-Vorlage); ein Button über dem Raster entfernt sie. Alles bleibt auf diesem PC.",
    tip: "Du findest etwas nicht? Durchsuche diese Hilfe oder starte unten bei „Ich will…“.",
    settings: [],
  },
  {
    id: "goals",
    section: "basics",
    title: "Ich will…",
    whatItIs: "Wähle ein Ziel und springe zum passenden Artikel.",
    goals: [
      ["Meinen ersten Prompt speichern", "creatingTiles"],
      ["Veränderliche Teile in einen Prompt einbauen", "placeholders"],
      ["Einen Prompt per Tastenkürzel einfügen", "hotkeys"],
      ["Mehrere Prompts der Reihe nach durchgehen", "rotation"],
      ["Einen älteren Prompt wiederfinden", "librarySearch"],
      ["Kacheln in Ordnern sortieren", "folders"],
      ["Einen Screenshot aufnehmen und markieren", "screenshotEditor"],
      ["Meinen Bildschirm aufnehmen", "screenRecording"],
      ["Text per Spracheingabe schreiben", "voiceDictation"],
      ["Text aus einem Bild lesen", "ocr"],
      ["Einen Prompt vertraulich halten", "confidentialTiles"],
      ["Meine Prompts sichern", "backupManager"],
      ["Meine Prompts auf einen anderen PC mitnehmen", "importExport"],
      ["Farben und Aussehen ändern", "appearanceThemes"],
      ["Eine gelöschte Kachel zurückholen", "trash"],
      ["Ein Problem lösen", "commonQuestions"],
    ],
    settings: [],
  },
  {
    section: "basics",
    title: "Einstellungen",
    whatItIs: "Das Einstellungsfenster enthält die alltäglichen Entscheidungen; alles Optionale liegt im Expertenmenü, das sich im selben Fenster öffnet.",
    howTo: [
      "Auf das Zahnrad in der oberen Leiste klicken, um es zu öffnen.",
      "Aussehen: Design, Sprache, Größe der Oberfläche, Schriftart und Größe der Kacheln, alle Tastenkürzel und Kurzinfos.",
      "Verhalten: immer im Vordergrund, beim Schließen im Hintergrund weiterlaufen, mit Windows starten und im Hintergrund starten.",
      "Daten: Import, Export, die Sicherungen und die Nutzungsstatistik.",
      "System: das Info-Fenster, die Update-Suche und automatische Updates.",
      "Eine portable Kopie beendet sich beim Schließen immer, statt im Hintergrund weiterzulaufen.",
    ],
    whatHappens:
      "Jede Änderung gilt sofort, ohne Speichern-Button. „Automatisch“ als Sprache folgt Windows und fällt auf Englisch zurück. „Einstellungen zurücksetzen“ stellt die Einstellungen auf die Vorgabe zurück und behält die Kacheln. Längere Aufbewahrungszeiten, größere Grenzen für Verlauf und Sicherungen, eigene Farbdesigns, Sprachmodelle und der Sync-Ordner bleiben. „Alle Daten löschen“ entfernt Prompts, Verlauf und Papierkorb und fragt vorher nach; die Einstellungen bleiben. Vorher wird eine Sicherung angelegt, die Bibliothek bleibt also im Sicherungsordner, bis du sie dort löschst.",
    settings: [],
  },
  {
    section: "basics",
    title: "Einführung",
    whatItIs: "Drei kurze Hinweise direkt an den echten Bedienelementen (Eingabefeld, erste Kachel und Bibliothek-Button), die direkt nach dem Erstellen der Beispiel-Kacheln einmal automatisch angezeigt werden.",
    howTo: [
      "Beim ersten Start: öffnet sich direkt nach dem Anlegen der Beispiel-Prompts automatisch.",
      "Später: über die Aktion „Einführung erneut zeigen“ im Expertenmenü erneut öffnen.",
      "Weiter, Enter oder → geht zum nächsten Hinweis, ← zurück.",
      "ESC oder „Überspringen“ beendet die Einführung jederzeit; ESC zeigt dazu, wo sie sich wieder öffnen lässt.",
    ],
    whatHappens:
      "Die Hinweise ändern keine Einstellung; der Button am letzten Hinweis und „Überspringen“ merken sie nur als gesehen. Ein beim ersten Start erscheinender Hinweis zum Datenordner oder zu WebView2 hat immer Vorrang; die Einführung wartet dann auf ihren Zeitpunkt. Ein Hinweis, dessen Bedienelement nicht zu sehen ist (noch keine Kachel), entfällt.",
    settings: ["Beim ersten Start automatisch öffnen: Expertenmenü → System & Daten → System"],
  },
  {
    section: "basics",
    title: "Das Raster",
    whatItIs: "Das Raster des Hauptfensters ist eine frei platzierbare Tafel für Kacheln, mit eigener Größe pro Ansicht.",
    howTo: [
      "Eine Kachel in eine beliebige leere Zelle ziehen.",
      "Eine Kachel auf einer besetzten Zelle loslassen, um beide zu tauschen.",
      "Eine Kachel auf einen Ansichts-Tab über dem Raster ziehen, um sie stattdessen in diese Ansicht zu verschieben.",
      "Ist „Prompt in mehreren Ansichten“ an, beim Ziehen auf einen Ansichts-Tab Strg gedrückt halten, um die Kachel in beiden Ansichten zu zeigen.",
      "Die Rastergröße per Rechtsklick auf einen Ansichts-Tab oder eine freie Stelle im Raster unter Rastergröße ändern.",
    ],
    whatHappens:
      "Eine Kachel behält ihre Zelle, bis sie bewegt wird; das Raster ordnet sich nie selbst neu. Das Verkleinern löscht keine außerhalb liegenden Kacheln; sie bleiben zugewiesen und erscheinen beim Vergrößern wieder. Ein Raster kann standardmäßig bis zu 20x20 groß sein; „Maximale Rastergröße“ im Expertenmenü hebt diese Grenze auf bis zu 50x50 an.",
    settings: ["Schnelle Rastergrößen-Steuerung, Rasterrahmen, maximale Rastergröße: Expertenmenü → Funktionen → Ansichten und Schnellraster"],
  },
  {
    id: "creatingTiles",
    section: "basics",
    title: "Kacheln anlegen",
    whatItIs: "Über reinen Text hinaus kann eine Kachel eine angehängte Datei, einen Screenshot oder eine gepickte Bildschirmfarbe tragen.",
    howTo: [
      "Dateianhang: ein Klick auf die Kachel kopiert die Datei selbst, nicht den Text.",
      "Screenshot-Werkzeug: einen Bereich oder ein ganzes Fenster direkt in eine neue Kachel erfassen.",
      "Farbpipette: einen beliebigen Bildschirmpixel picken; kopiert als Hex, RGB oder HSL.",
      "Ziehen und Ablegen: eine Datei oder ein Bild direkt auf das Raster ziehen.",
    ],
    whatHappens: "Die angehängte Datei, der Screenshot oder die Farbe wird zum Inhalt der Kachel; ein späteres Kopieren liefert diese Datei, dieses Bild oder diese Farbe, nie Text. Ein Anhang aus reinem Text, Markdown, JSON oder CSV zeigt seine ersten Zeilen direkt im Editor unter der Dateizeile, immer als reiner Text.",
    settings: ["Dateianhang, Kopie einer angehängten Datei behalten und mit der Kachel löschen, Textvorschau für Anhänge: Expertenmenü → Funktionen → Anhänge und Eingabe", "Screenshot-Werkzeug: Expertenmenü → Aufnehmen → Screenshot", "Farbpipette: Expertenmenü → Aufnehmen → Farbpipette"],
  },
  {
    section: "basics",
    title: "Der Editor",
    whatItIs: "Der Editor ist im Kern ein einfaches Textfeld; einige Funktionen wie Markdown-Vorschau und private Notizen verleihen ihm Struktur und Versionen.",
    howTo: [
      "Editor einer Kachel öffnen: zweimal schnell mit rechts auf die Kachel klicken oder Bearbeiten in ihrem Menü.",
      "Markdown-Vorschau, Syntax-Hervorhebung, Versionen oder private Notizen im Expertenmenü anpassen.",
    ],
    whatHappens:
      "Die Versionen speichern jede Änderung bis zur Obergrenze im Expertenmenü (Standard 20); die ältesten fallen zuerst weg, alle, wenn die Kachel den Papierkorb verlässt. Wiederherstellen holt eine zurück; per Rechtsklick auf eine Version behält „Als neuen Eintrag anlegen“ sie als eigene Kachel. Private Notizen werden nie mit dem Text kopiert; eine Exportdatei enthält sie aber. Der offene Text wird alle paar Sekunden als Entwurf gespeichert; schließt sich das Fenster oder die App zuvor, bietet der nächste Start ihn einmal wieder an (nie bei einem vertraulichen Prompt). Ein Text mit Markdown legt beim Kopieren zusätzlich die gerenderte Fassung ab, für Word oder eine Mail-App; ein Textfeld bekommt weiter den Markdown-Text, ein vertraulicher Prompt nur Text.",
    settings: ["Markdown-Vorschau, Syntax-Hervorhebung, Versionen und wie viele je Prompt, private Notizen, Textfeld in dicktengleicher Schrift, Live-Längenzähler: Expertenmenü → Funktionen → Editor", "Hinweis auf ähnliche Prompts beim Speichern: Expertenmenü → System & Daten → Daten & Wartung"],
  },
  {
    section: "basics",
    title: "Das Expertenmenü",
    whatItIs: "Das Expertenmenü hält jede optionale Funktion hinter einem eigenen Schalter mit ihren Parametern.",
    howTo: [
      "Einstellungen, dann das Expertenmenü öffnen.",
      "Einen Tab wählen, oder im Suchfeld tippen, um alle Tabs auf einmal zu durchsuchen.",
      "„Nur geänderte“ einschalten, um nur das zu sehen, was an den Standardwerten angepasst wurde.",
    ],
    whatHappens:
      "Eine standardmäßig deaktivierte Funktion trägt ein kleines Punkt-Badge an ihrer Beschriftung, mit der Kurzinfo, dass sie standardmäßig aus ist. Zurücksetzen funktioniert auf drei Ebenen: das eigene Rückgängig-Symbol eines Werts, das Zurücksetzen-Symbol einer ganzen Gruppe in ihrer Überschrift, oder alles auf einmal über die allgemeine Zurücksetzen-Aktion. Die Suche findet auch Einstellungen außerhalb des Expertenmenüs, etwa im Einstellungsfenster oder auf der Seite der Sicherungen, mit einem Hinweis, wo sie liegen; ein Klick öffnet diese Stelle.",
    settings: [],
  },
  {
    section: "basics",
    title: "Tastaturnavigation",
    whatItIs: "Pfeiltasten bewegen einen Fokusring über das Raster für rein tastaturbasiertes Kopieren.",
    howTo: [
      "Die Pfeiltasten bewegen den Fokusring, Enter oder Leertaste kopiert.",
      "Tab springt wie gewohnt weiterhin durch Buttons und Felder überall sonst in der App.",
    ],
    whatHappens: "Der Fokusring blendet sich kurz nach Fokusverlust des Fensters aus, damit er nicht auf einer Kachel verweilt, sobald eine andere App genutzt wird.",
    settings: [],
  },
  {
    id: "commonQuestions",
    section: "basics",
    title: "Häufige Fragen",
    whatItIs: "Dieser Abschnitt beantwortet die am häufigsten auftauchenden Fragen.",
    howTo: [
      "„Mein Screenshot ist leer“: Der Aufnahme-Ausschluss ist gewollt; wenn du ihn nicht willst, schalte im Expertenmenü die Screenshot-Option ein.",
      "„Die App startet nicht“: sie benötigt die Microsoft-WebView2-Laufzeit, vom Installer automatisch angeboten.",
      "„Ich finde eine Einstellung nicht“: das Suchfeld im Expertenmenü durchsucht alle Tabs auf einmal.",
      "„Ein Tastenkürzel bewirkt nichts“: eine andere App hält diese Kombination möglicherweise bereits; Prompt Saver nennt sie dir und versucht es jede Minute wieder.",
    ],
    settings: [],
  },
  {
    section: "features",
    title: "Kopieren",
    whatItIs: "Kopieren ist der Ablauf zwischen dem Klick auf eine Kachel und dem Eintreffen ihres Texts in der Zwischenablage.",
    howTo: [
      "Einmaliger Klick auf eine Kachel kopiert sie.",
      "Schneller zweiter Klick oder Enter fügt den Text zusätzlich ein, falls Auto-Einfügen eingeschaltet ist (standardmäßig aus).",
      "Ist „Prompt in eine andere App ziehen“ eingeschaltet (standardmäßig aus), legt Alt-Ziehen einer Kachel auf ein anderes Fenster ihren Text direkt dort ab.",
    ],
    whatHappens:
      "Eine Kette fasst nacheinander angeklickte Kacheln zu einem Eintrag in der Zwischenablage zusammen, statt dass jede die vorige überschreibt. Der Ketten-Button in der oberen Leiste startet sie, der nächste Tipp beendet sie; „Kette hier starten“ im Rechtsklickmenü einer Textkachel beginnt eine mit dieser Kachel. Eine Kette übersteht den Wechsel in eine andere App. Strg+V im App-Fenster beendet eine Kette aus dem Kachelmenü; eine mit dem Ketten-Button gestartete nur, wenn „Kette: bleibt nach dem Kopieren aktiv“ ausgeschaltet ist.",
    settings: ["Prompt-Ketten, Kettenstart im Kachelmenü, was zwischen verketteten Schritten steht, Kettenmodus nach dem Kopieren eingeschaltet lassen: Expertenmenü → Funktionen → Kette", "Auto-Einfügen bei Doppelklick, Tastenkürzel pro Kachel, Enter nach Auto-Einfügen, Drag-out und welche Taste herauszieht oder verschiebt, Fenster nach dem Kopieren ausblenden, Größe der Kopierblase: Expertenmenü → Funktionen → Kopieren"],
    sketches: ["flowToTarget", "chainSteps"],
  },
  {
    id: "placeholders",
    section: "features",
    title: "Platzhalter",
    whatItIs:
      "Platzhalter-Markup im Text einer Kachel öffnet ein Ausfüll-Popup, bevor der fertige Text die Zwischenablage erreicht.",
    howTo: [
      "{?PlatzhalterName} irgendwo in den Text eintippen.",
      "Oder unter dem Textfeld auf „Platzhalter einfügen“ klicken: das öffnet den Platzhalterbereich.",
      "Für einen sich selbst ausfüllenden Wert unter dem Textfeld den Chip eines automatischen Platzhalters anklicken statt zu tippen.",
      "Klick auf die Kachel zum Kopieren: das Ausfüll-Popup öffnet sich automatisch.",
      "Pro Platzhalter einen Wert eingeben, bei Auswahl-Platzhaltern einen wählen, dann bestätigen.",
    ],
    whatHappens:
      "Nur der ausgefüllte Text erreicht die Zwischenablage; das rohe {?...}-Markup wird nie kopiert. Ein automatischer Platzhalter (Datum, Uhrzeit, Zwischenablage, UUID) wird mit einem @ davor geschrieben, {?@date}, und füllt sich ganz ohne Popup selbst aus. Das Popup kann sich den zuletzt eingetippten Wert eines Platzhalters merken und ihn wieder anbieten. Prompts mit der älteren Schreibweise {#{Name}#} werden automatisch umgeschrieben.",
    settings: ["Automatische Platzhalter, Auswahl-Platzhalter, Letzte Auswahl merken, Platzhalter-Werte merken, Datums- und Zeitformat: Expertenmenü → Funktionen → Platzhalter"],
    sketches: ["placeholderAnatomy"],
  },
  {
    id: "hotkeys",
    section: "features",
    title: "Tastenkürzel",
    whatItIs:
      "Tastenkürzel wirken aus jeder App: eines öffnet den Schnellstarter, jede Kachel kann ein eigenes haben, und auch Spracheingabe und Bildschirmaufnahme (beenden, pausieren) haben welche.",
    howTo: [
      "Das globale Tastenkürzel in Einstellungen → Tastenkürzel, Zeile „Schnellstarter“, festlegen (Standard: Strg+Alt+P).",
      "Einer Kachel im Editor ein eigenes Tastenkürzel geben.",
      "Wählen, ob das Tastenkürzel nach dem Kopieren auch einfügen soll.",
      "„Tastenkürzel“ in den Einstellungen öffnet eine Liste.",
      "Oben stehen globale Tastenkürzel und die der Kacheln, durchsuchbar, darunter die Tasten jedes Fensters.",
      "Jede Zeile wird dort direkt umbelegt oder gelöscht.",
      "Ist eine Kombination bereits vergeben, erklärt das Feld den Grund, statt sie stillschweigend zu akzeptieren.",
    ],
    whatHappens:
      "Eine Kombination muss Strg oder Alt enthalten; Shift allein oder eine bloße Taste wird abgelehnt, damit normales Tippen nie verschluckt wird. Das App-Tastenkürzel gewinnt bei einem Konflikt immer; bei Kacheln behält die erste in der Liste eine geteilte Kombination. Der Import einer Sicherung mit kollidierendem Tastenkürzel verwirft das verlierende, statt den Import abzubrechen, und die Zusammenfassung nennt die Anzahl der verworfenen. Eine Kachel mit eigenem Tastenkürzel zeigt ein kleines Tastatursymbol.",
    settings: [
      "Globales Tastenkürzel, alle Tastenkürzel: Einstellungen → Tastenkürzel",
      "Eigene Tastenkürzel pro Kachel, Einfügen nach Kopieren: Expertenmenü → Funktionen → Kopieren",
      "Tastenkürzel-Symbol: Expertenmenü → Kacheln → Kacheln",
    ],
  },
  {
    id: "rotation",
    section: "features",
    title: "Rotation",
    whatItIs: "Eine Kachel kann eine Liste von Texten statt nur einem tragen; jede Kopie liefert den nächsten Eintrag.",
    howTo: [
      "Zuerst die Rotation einschalten (neu installiert ist sie aus): Expertenmenü → Funktionen → Rotation.",
      "Im Editor einer Kachel „Erweiterte Optionen“ öffnen und „Rotation“ einschalten.",
      "Die Liste der Rotationstexte ersetzt dann das normale Textfeld.",
      "Mit „+ Rotationstext“ weitere Rotationstexte hinzufügen; Symbole daneben sortieren um oder entfernen sie.",
      "„Der Reihe nach“ oder „Zufällig“ (ohne Wiederholung, bis alle Texte dran waren) wählen.",
      "Die Kachel wie gewohnt kopieren: sie liefert immer den nächsten Eintrag, ohne zu fragen, welchen.",
    ],
    whatHappens:
      "Ein Badge wie „2/5“ zählt auf einer Raster-Kachel, einem Schwebeknopf und einem Mitglied eines Desktop-Ordners hoch. Im Reihenfolge-Modus zeigt es die Position, im Zufallsmodus die Ziehungen im aktuellen Durchlauf und beginnt wieder bei 1, sobald jeder Text einmal drankam. Der Zählerstand übersteht Neustarts und vollständige Sicherungen. Mit „Beim Einfügen rotieren“ wechselt eine Kachel auch bei jedem echten Einfügen zum nächsten Text, nicht nur beim Kopieren.",
    settings: ["Rotation, Standard „Der Reihe nach“ oder „Zufällig“, Badge, beim Einfügen rotieren: Expertenmenü → Funktionen → Rotation. Der Schalter pro Kachel steht im Editor unter „Erweiterte Optionen“."],
  },
  {
    section: "features",
    title: "Schwebeknöpfe",
    whatItIs: "Schwebeknöpfe liegen immer im Vordergrund, außerhalb des Hauptfensters, über jeder anderen App, und kopieren mit einem Klick.",
    howTo: [
      "Rechtsklick auf eine Kachel, dann „Schwebeknopf anzeigen“, um sie als Schwebeknopf anzuheften.",
      "Den Schwebeknopf ziehen, um ihn zu bewegen; Rechtsklick für Größe, Bearbeiten oder Entfernen.",
    ],
    whatHappens: "Positionen bleiben nach Neustarts erhalten. Ein Schwebeknopf, dessen gespeicherter Bildschirm nicht mehr angeschlossen ist, öffnet sich auf dem Hauptbildschirm, als geparkt markiert, und springt von selbst zurück, sobald dieser Bildschirm wieder da ist. Eine Aktion im Expertenmenü holt alle schwebenden Fenster auf einmal auf den Hauptbildschirm.",
    settings: ["Schwebeknöpfe, Deckkraft und Schriftgröße der Schwebeknöpfe, alle schwebenden Fenster zurückholen: Expertenmenü → Funktionen → Schwebeknöpfe & Ordner"],
  },
  {
    id: "folders",
    section: "features",
    title: "Ordner",
    whatItIs: "Dieselbe Geste gruppiert an zwei Stellen: ein Element auf ein gleichartiges ziehen, um es in einen Ordner aufzunehmen.",
    howTo: [
      "Einen Schwebeknopf auf einen anderen ziehen, um einen Ordner auf dem Desktop zu bilden.",
      "Im Hauptfenster Umschalt gedrückt halten und eine Kachel auf eine andere ziehen, um einen Ordner im Raster zu bilden.",
      "Ein Mitglied wieder herausziehen, um es freizugeben.",
    ],
    whatHappens:
      "Ohne Umschalt tauschen zwei Kacheln nur den Platz; auf einem vorhandenen Ordner abgelegt, kommt eine Kachel ohne Taste hinein. Ein Ordner liegt dort, wo er angelegt wurde, im Raster oder auf dem Desktop. Ein Desktop-Ordner zeigt bis zu vier Vorschauen seiner Mitglieder; die Kurzinfo nennt die ersten beiden und die Gesamtzahl. Ein Raster-Ordner zeigt seine Mitglieder als kleine Karten, mit Namen, wo Platz ist, und eine Zähl-Plakette in der Ecke. Das Herausziehen eines Mitglieds gibt es frei, und der Ordner löst sich auf, sobald nur noch eines übrig ist. Eine Kachel gehört immer nur zu einem Raster-Ordner gleichzeitig.",
    settings: ["Ordner: Expertenmenü → Funktionen → Schwebeknöpfe & Ordner"],
    sketches: ["folderTypes"],
  },
  {
    section: "features",
    title: "Infobereich-Menü",
    whatItIs: "Das Rechtsklick-Menü des Infobereich-Symbols bietet schnellen Zugriff, ohne das Hauptfenster zu öffnen.",
    howTo: ["Rechtsklick auf das Infobereich-Symbol.", "Einen Eintrag aus „Zuletzt benutzt“ oder „Favoriten“ wählen, um ihn sofort zu kopieren."],
    whatHappens: "Das Menü kopiert direkt aus dem Infobereich; das Hauptfenster muss dafür nicht geöffnet werden. Das Menü erscheint als abgerundetes Fenster im Design der App; ausgeschaltet kommt das schlichte Windows-Menü. Tippen ins Suchfeld des Infobereich-Menüs öffnet den Schnellstarter mit dem Getippten.",
    settings: ["Infobereich-Menü im Windows-11-Stil, Suchfeld, Bereich für zuletzt Benutztes, Bereich für Favoriten, Anzahl der Einträge: Expertenmenü → Funktionen → Infobereich-Menü"],
  },
  {
    section: "features",
    title: "Schnellstarter",
    whatItIs:
      "Der Schnellstarter ist ein kleines, immer im Vordergrund liegendes Popup, das beim Tippen Name und Text jeder Kachel durchsucht: ein einfacher Text-Treffer, kein unscharfer Abgleich. Ein Treffer im Namen steht über einem Treffer im Text, aber ein Tippfehler findet nichts.",
    howTo: ["Strg+Alt+P, oder das konfigurierte Tastenkürzel, von überall drücken.", "Tippen zum Suchen, dann Klick oder Enter auf einem Ergebnis zum Kopieren."],
    whatHappens: "Der Launcher schließt sich direkt nach dem Kopieren selbst, sodass er nie auf dem Bildschirm bleibt. Eine Zeile unten nennt die Tasten.",
    settings: [],
  },
  {
    section: "features",
    title: "Mehrere Ansichten",
    whatItIs:
      "Eine Ansicht ist eine Rasterseite mit eigener Größe und Anordnung.",
    howTo: [
      "Klick auf Plus neben den Ansichts-Tabs fügt eine Ansicht hinzu.",
      "Rechtsklick auf einen Tab zum Umbenennen, Größenändern, Umfärben oder Löschen.",
      "Einen Tab mit „Weiter nach links“ oder „Weiter nach rechts“ aus seinem Menü verschieben, oder ihn auf einen anderen Tab ziehen.",
    ],
    whatHappens: "Eine Kachel sitzt normalerweise in genau einer Ansicht (wird sie woanders abgelegt, wandert sie dorthin), außer „Prompt in mehreren Ansichten“ ist aktiv. Das Löschen einer Ansicht löscht nicht die dort platzierten Kacheln; eine auch anderswo gezeigte Kachel funktioniert dort weiter.",
    settings: ["Mehrere Ansichten, Kachel in mehreren Ansichten, Ziehen auf einen Ansichts-Tab, höchste Zahl an Ansichten: Expertenmenü → Funktionen → Ansichten und Schnellraster"],
  },
  {
    section: "features",
    title: "Spracheingabe",
    id: "voiceDictation",
    whatItIs: "Der Mikrofon-Button {icon:mic} verwandelt Sprache in Text, standardmäßig mit einem lokalen Whisper-Modell auf deinem PC oder auf Wunsch über die Online-Spracherkennung von Microsoft.",
    howTo: [
      "Auf das Mikrofonsymbol neben der Eingabeleiste klicken, oder im Editor einer Kachel.",
      "Sprechen; der Text erscheint, während er erkannt wird.",
      "Erneut klicken, ESC drücken, oder speichern/schließen, um zu stoppen.",
    ],
    whatHappens:
      "Eine neue Installation erkennt Sprache mit einem lokalen Whisper-Modell, es verlässt also keine Aufnahme deinen PC. Die Online-Spracherkennung von Microsoft wird genutzt, wenn du sie wählst, oder auf einem PC ohne AVX2: Deine Sprachaufnahme geht dann an Microsoft, während du sprichst. Sie startet erst nach deiner Einwilligung im Zustimmungsdialog; dabei wird auch die Online-Spracherkennung in Windows eingeschaltet. Das Ausschalten von „Online-Erkennung erlauben“ zieht die Zustimmung zurück. Gesprochene Wörter wie „Komma“ oder „neue Zeile“ werden zu Satzzeichen; „wörtlich“ vor einem Wort tippt es stattdessen. Whisper setzt Satzzeichen selbst, deshalb zählt so ein Wort dort nur, wenn du es allein zwischen zwei Pausen sagst. Das lokale Whisper-Modell erkennt die unter „Sprache der Spracheingabe“ gewählte Sprache, bei der automatischen Einstellung die Sprache der App. Mit dem globalen Tastenkürzel landet der Text in der Zwischenablage, wird eingefügt oder geht in die Eingabeleiste, je nach „Ziel des Tastenkürzels für die Spracheingabe“. Die Kurzinfo des Infobereich-Symbols zeigt während der Spracheingabe „Aufnahme läuft…“. Im Expertenmenü unter Spracheingabe wählt „Erkennung“ zwischen einem lokalen Whisper-Modell, das komplett auf deinem PC läuft, und der Online-Spracherkennung von Microsoft. Eine neue Installation startet mit Whisper (ein PC ohne AVX2 startet online, eine ältere Installation behält ihre Wahl): Der erste Klick auf das Mikrofon öffnet die Modellverwaltung mit markiertem Modell für deinen PC. „Whisper-Modelle…“ öffnet sie jederzeit: Sie fragt einmal vor dem Download nach und lässt dich zwischen geladenen Modellen wechseln oder eines löschen. „Speicherort ändern…“ verschiebt alle Modelldateien in einen Ordner deiner Wahl, auch auf ein anderes Laufwerk; dabei wird kopiert, geprüft und erst dann der alte Ort geleert, bei einem Fehler bleibt alles beim Alten. Solange ein Download oder eine Spracheingabe läuft, geht das nicht. „Standard wiederherstellen“ holt die Modelle zurück. Neben Basis, Klein und Groß (Turbo) gibt es größere: Groß (Turbo) mit 8 Bit und in voller Genauigkeit sowie Groß v3 kompakt und in voller Genauigkeit (3,1 GB). Jedes zeigt seinen genauen Dateinamen und einen Link „Downloadseite“ zu seiner Seite bei Hugging Face. Ein Modell, das mehr Arbeitsspeicher braucht als dein PC hat, lässt sich laden, aber nicht verwenden, und nennt den Bedarf. Sie braucht einen Prozessor mit AVX2. „Grafikkarte nutzen“ kann Whisper mit einer geeigneten Karte beschleunigen. Kann sie das Modell nicht ausführen, läuft die Erkennung auf dem Prozessor weiter. „Modell geladen lassen“ legt fest, wie lange das Modell nach der Spracheingabe im Speicher bleibt (standardmäßig 60 Minuten), für Grafikkarte und Prozessor. „Modell beim App-Start laden“ lädt es nach dem Start im Hintergrund, damit die erste Spracheingabe nicht warten muss.",
    settings: ["Spracheingabe, Erkennungs-Engine, Mikrofon, Satzzeichen-Befehle, automatische Großschreibung, Stille-Auto-Stopp, Einfügeposition, globales Tastenkürzel: Expertenmenü → Funktionen → Spracheingabe", "Whisper-Modelle, Grafikkarte, Modell geladen lassen, Modell beim App-Start laden: Expertenmenü → Funktionen → Whisper (lokal)"],
  },
  {
    section: "features",
    title: "Sprachpakete",
    whatItIs: "Texterkennung und Windows-Spracherkennung verwenden Windows' eigene Sprachpakete und denselben Installationsdialog. Jede braucht ihr eigenes Paket; das lokale Whisper-Modell braucht keines.",
    howTo: [
      "Die Sprache im Expertenmenü unter „Sprache der Texterkennung“ oder „Sprache der Spracheingabe“ wählen; die Listen zeigen die installierten Pakete.",
      "Ohne installiertes Paket bietet die Texterkennung den Installationsdialog in einer Meldung an, die Windows-Spracherkennung öffnet ihn direkt.",
      "Zum Installieren eines Pakets sind Administratorrechte erforderlich: Windows fragt einmal über den eigenen Bestätigungsdialog danach.",
      "„Sprachen der Texterkennung verwalten…“ oder „Windows-Sprachpakete verwalten…“ unter dem Sprach-Dropdown im Expertenmenü öffnet diesen Dialog erneut.",
    ],
    whatHappens:
      "Bei manchen Windows-Versionen sind selbst zum Auflisten der installierten Pakete Administratorrechte erforderlich. In diesem Fall führt ein Button die Prüfung über dieselbe Administratorabfrage erneut aus. Eine Hintergrundüberwachung erkennt, wenn sich die Version eines installierten Pakets geändert hat oder ein Windows-Update es unbemerkt entfernt hat, und meldet es, ohne selbst neu zu installieren. Mit „Später“ im Hinweis schiebst du ihn um eine Woche auf.",
    settings: [],
  },
  {
    section: "capture",
    title: "Screenshot-Werkzeug",
    whatItIs: "Das Screenshot-Werkzeug erfasst einen Teil oder den gesamten Bildschirm, bereit zum Einfügen, Markieren oder Speichern als Datei oder Kachel.",
    howTo: [
      "Auf das Kamerasymbol klicken.",
      "Einen Bereich ziehen oder ein Fenster anklicken, um es ganz zu erfassen.",
      "Der Screenshot-Editor öffnet sich: dort die Aufnahme als Datei oder Kachel speichern, oder ihn einfach schließen und einfügen.",
      "Rechtsklick auf das Kamerasymbol: Screenshot aufnehmen oder mit „Screenshots verwalten…“ gespeicherte Screenshots öffnen, kopieren oder löschen.",
    ],
    whatHappens:
      "Die eigenen Fenster der App werden für den Moment der Aufnahme ausgeblendet, sodass sie nie im Bild landen. Das Ergebnis erreicht sofort die Zwischenablage; das Speichern als Kachel oder Datei ist ein separater, optionaler Schritt. Beim Speichern im Screenshots-Ordner wird nie eine vorhandene Datei ersetzt; die Aufnahme bekommt den nächsten freien Namen.",
    settings: ["Screenshot-Werkzeug, Speicherort, Format und Qualität, Aufnahmeverzögerung: Expertenmenü → Aufnehmen → Screenshot", "Screenshots immer speichern: Expertenmenü → Aufnehmen → Screenshot"],
  },
  {
    section: "capture",
    title: "Screenshot-Editor",
    id: "screenshotEditor",
    whatItIs: "Öffnet sich direkt nach einer Aufnahme, bevor der Screenshot gespeichert wird: zum Zuschneiden, Markieren und Beschriften, bevor daraus eine Kachel wird.",
    howTo: [
      "Einen Screenshot aufnehmen; der Editor öffnet sich automatisch über der Aufnahme.",
      "Ein Werkzeug aus der Symbolleiste wählen: Zuschneiden, Stift, Marker, Linie, Pfeil, Rechteck, Ellipse, Text, Schritt-Nummer, Verpixeln, Fokusbereich oder Hand.",
      "Ziehe die Ränder oder Ecken des Rahmens, um zuzuschneiden.",
      "Rechtsklick auf ein Rechteck, eine Ellipse, Linie, einen Pfeil oder eine verpixelte Fläche dupliziert oder löscht es; ein Fokusbereich lässt sich nur löschen.",
      "Pfeiltasten verschieben die gewählte Form, Strg+Pfeil ändert ihre Größe, Umschalt macht größere Schritte, ESC hebt die Auswahl auf.",
      "„Größe ändern“ ändert die echte Pixelgröße des Bildes; „Original zeigen“ (oder V) zeigt die unbearbeitete Aufnahme, solange gedrückt, ein Tippen hält sie fest.",
      "Eine halbe Sekunde nach der letzten Änderung wird das bearbeitete Bild kopiert und lässt sich direkt einfügen.",
      "Die untere Leiste speichert den Screenshot als Datei, macht ihn zur Kachel oder startet einen neuen Screenshot.",
      "„Kopieren und schließen“ (auch ESC) legt das Ergebnis in die Zwischenablage; bei ungespeicherten Änderungen fragt der Editor vorher.",
    ],
    whatHappens:
      "Jede Bearbeitung ist ein Rückgängig-Schritt, bis zu 50 Stück; Duplizieren, Löschen, Größe ändern und eine Folge von Pfeiltasten-Schritten zählen je als ein Schritt. Beim Verpixeln wird immer der ursprüngliche Screenshot verwendet, nie eine bearbeitete Ebene; frühere Markierungen werden so nicht verschmiert. Das Einrasten richtet eine Form beim Ziehen am Bildrand, an der Mitte und an anderen Formen aus, mit dünner Hilfslinie; mit gehaltener Alt-Taste wird frei gezogen.",
    settings: ["Screenshot-Editor, Standardwerkzeug, Einrasten an Kanten, Texthintergrund, Standardfarbe: Expertenmenü → Aufnehmen → Screenshot-Editor. Der Editor merkt sich die zuletzt benutzte Größe jedes Werkzeugs. Er öffnet auch mit dem zuletzt benutzten Werkzeug, außer es ist ein festes Standardwerkzeug eingestellt.", "Mausrad in Zahlenfeldern: Expertenmenü → Aufnehmen → Beide Editoren"],
  },
  {
    section: "capture",
    title: "Datei im Editor öffnen",
    whatItIs: "Öffnet ein vorhandenes Bild oder Video in dem Editor, den sein Inhalt verlangt, statt einen Editor nur über eine frische Aufnahme zu erreichen.",
    howTo: [
      "Rechtsklick auf den Screenshot- {icon:screenshot} oder Aufnahme-Button {icon:record}, „Datei im Editor öffnen“ wählen und die Datei aussuchen.",
      "Oder per Rechtsklick auf eine Bild- oder Videokachel oder eine Bibliothekszeile Bild bearbeiten oder Video bearbeiten wählen.",
      "Wie gewohnt bearbeiten; beim Speichern wird nach dem Ziel gefragt.",
    ],
    whatHappens:
      "Der Inhalt der Datei entscheidet, welcher Editor sich öffnet, nicht ihre Endung: ein Video mit einer Bild-Endung öffnet trotzdem den Video-Editor. Der Editor arbeitet immer auf einer Kopie, das Original wird also nie verändert; der Speichern-Dialog startet im Ordner der Ausgangsdatei. Eine Datei über 2 GB wird abgelehnt, bevor sie geladen wird.",
    settings: [],
  },
  {
    section: "capture",
    title: "Bildschirmaufnahme",
    id: "screenRecording",
    whatItIs: "Nimmt ein Fenster, einen Bildschirm oder einen gezogenen Bereich als Video auf, neben dem Screenshot-Werkzeug.",
    howTo: [
      "Auf den Aufnahme-Button {icon:record} klicken.",
      "Ein Fenster anklicken, einen Bereich ziehen oder für den ganzen Bildschirm auf den freien Desktop klicken, in derselben Übersicht wie beim Screenshot-Werkzeug.",
      "Ein Countdown zählt optional herunter, bevor die Aufnahme startet.",
      "Eine an den Bildschirm angepasste Bedienleiste zeigt Laufzeit und Größe, zwei Ton-Stummschalt-Buttons sowie Pause/Fortsetzen, Stopp und Verwerfen.",
      "Zwei optionale globale Tastenkürzel und das Infobereich-Menü können die Aufnahme ebenfalls stoppen oder pausieren.",
      "Eine Fensteraufnahme über alle Bildschirme oder den aktuellen Bildschirm bekommt einen Button, der das Ziel wechselt, ohne neu zu beginnen.",
      "Nach dem Stopp: Speichern, Video-Editor, Im Explorer zeigen, Verwerfen; unter Mehr… Als Kachel, Speichern unter…, Kopieren, Speicherordner.",
      "Rechtsklick auf den Aufnahme-Button: Aufnahme starten oder beenden, oder mit „Aufnahmen verwalten…“ Aufnahmen abspielen, exportieren oder löschen.",
    ],
    whatHappens:
      "Aufgenommen wird immer MP4 (H.264); die Qualitätsstufen Klein, Hoch und Verlustfrei tauschen Dateigröße gegen Bildschärfe. Ein Format-Feld kann das Ergebnis danach in WebM, AVI oder GIF umwandeln (GIF: höchstens 30 Sekunden, kein Ton). Jedes Format außer MP4 sowie Verlustfrei braucht ffmpeg. Bei Bedarf bietet dir die App den Download an. Systemton und Mikrofon landen in getrennten Spuren; die Mikrofonspur bleibt stumm, bis du sie im Video-Editor dazunimmst. Steht das Mikrofon auf Automatisch, folgt die Aufnahme dem Windows-Standardgerät; ein selbst gewähltes Mikrofon beendet beim Abziehen nur seine eigene Spur. „Video-Editor“ öffnet den Editor; wer den Dialog ohne Speichern oder Kopieren schließt, verwirft den Clip. Die Leiste lässt sich überallhin ziehen, folgt dann nicht mehr dem Fenster und ist nie Teil des Videos. Schließt sich das aufgenommene Fenster, stoppt die Aufnahme und behält, was sie hat. „Aufnahmen verwalten…“ öffnet die Aufnahmenverwaltung: eine Vorschau-Kachel pro Aufnahme, Sortierung, Filter und Namenssuche. Ein Klick zeigt die Aufnahme groß und spielbar, mit Buttons zum Bearbeiten, Kopieren, Exportieren und Löschen. Gelöschte Dateien warten eine Zeit lang unter „Kürzlich verworfen“. Nicht verwendete Aufnahmen werden standardmäßig nach 90 Tagen gelöscht (0 behält sie für immer). Die optionale Tastenanzeige zeichnet Tastennamen und Zeiten auf, auch getippte Buchstaben, und lässt ein Passwortfeld nur aus, wenn Windows es meldet; bei vertraulichen Eingaben „Nur Tastenkürzel“ einschalten.",
    settings: [
      "Bildschirmaufnahme, Countdown, Bitrate, Qualität, Format, Aufnahmeordner und Aufräumen: Expertenmenü → Aufnehmen → Bildschirmaufnahme",
      "Mauszeiger, Tonquellen und -gerät, Stopp-/Pause-Tastenkürzel, Einträge im Infobereich-Menü, Tastenanzeige, Rahmen um einen aufgenommenen Bereich und seine Farbe: Expertenmenü → Aufnehmen → Während der Aufnahme",
    ],
  },
  {
    section: "capture",
    title: "Kameraaufnahme",
    whatItIs: "Nimmt die Kamera in ein eigenes Video auf, allein oder neben einer Bildschirmaufnahme.",
    howTo: [
      "Die Kameraaufnahme im Expertenmenü einschalten.",
      "Rechtsklick auf den Aufnahme-Button {icon:record} und „Kamera aufnehmen“ wählen.",
      "Im eigenen Fenster die Vorschau prüfen, Tonquelle, Auflösung und Ordner wählen, dann Start.",
    ],
    whatHappens:
      "Das Kamerafenster bleibt während der ganzen Aufnahme offen und im Vordergrund, die Kamera läuft also nie unbemerkt. Die Kamera landet in einer eigenen Datei und wird nie in eine Bildschirmaufnahme eingebrannt. Während einer Bildschirmaufnahme gestartet, merkt sich die Kamera, wann sie dazukam. Stoppe zuerst die Bildschirmaufnahme und dann die Kamera: Der Video-Editor öffnet dann die Bildschirmaufnahme mit der Kamera als verschiebbarer Überlagerung darüber. In der anderen Reihenfolge öffnet sich das Kameravideo allein.",
    settings: ["Kameraaufnahme, Standardkamera, Auflösung, Bildrate: Expertenmenü → Aufnehmen → Kameraaufnahme"],
  },
  {
    section: "capture",
    title: "Video-Editor",
    whatItIs: "Ein kleiner Editor für eine fertige Aufnahme oder ein angehängtes Video, geöffnet aus dem Ergebnisdialog einer Aufnahme oder über das Rechtsklick-Menü eines Video-Prompts.",
    howTo: [
      "Bei einer frischen Aufnahme: im Ergebnisdialog auf Video-Editor klicken.",
      "Bei einem gespeicherten Video-Prompt: rechtsklicken und „Video bearbeiten“ wählen.",
      "Zuschneiden, Kürzen, Geschwindigkeit ändern, Ein- und Ausblenden sowie die Größe ändern, per Maßen, Prozentwert oder Schnellauswahl.",
      "Bild-, Rahmen-, Text-, Verpixelungs- oder Fokusbereich-Overlays auf der Zeitleiste hinzufügen.",
      "Exportieren: Bei reinem Kürzen greift ein verlustfreier Schnellpfad, sonst wird der Clip einmal neu kodiert.",
    ],
    whatHappens:
      "Bis zum Export wird nichts verarbeitet: Die Live-Vorschau spielt die Bearbeitungen direkt ab. Die Vorschau zoomt mit dem Mausrad bis 8× und lässt sich durch Ziehen verschieben (mittlere Taste immer, linke, sobald hineingezoomt ist), um ein kleines Overlay genau zu platzieren. Das Exportziel ist ein Eingabefeld: den Pfad eintippen, oder „Exportieren nach…“ wählen, um nur den Ordner zu wechseln; nach einem Export verschiebt „Speichern unter…“ das Video an einen anderen Ort. „Kopieren“ daneben verzichtet auf einen Namen: Es exportiert in eine temporäre Kopie (nach einer Stunde entfernt, während die App läuft oder bei einem späteren Start) und legt sie in die Zwischenablage. GIF hat nie Ton und ist in der Auflösung begrenzt. „Video hinzufügen“ legt einen weiteren Clip als Überlagerung darüber, und die Überlagerung „Tasten“ macht aus den während einer Aufnahme gedrückten Tasten ein Tastaturbild. Zuschnitt und Überlagerungen rasten beim Ziehen an Bildkanten, Mitte und anderen Überlagerungen ein; mit gehaltener Alt-Taste wird frei gezogen. Unfertige Schnitte werden gemerkt: Das erneute Öffnen derselben Aufnahme bietet das Weitermachen an. Eine vorhandene Datei wird nie ersetzt, der Export nimmt den nächsten freien Namen.",
    settings: ["Video-Editor, Einrasten an Kanten: Expertenmenü → Aufnehmen → Video-Editor", "Unfertige Video-Bearbeitungen merken, und wie viele Tage: Expertenmenü → Aufnehmen → Beide Editoren"],
    sketches: ["editorTimeline"],
  },
  {
    section: "capture",
    title: "Texterkennung (OCR)",
    id: "ocr",
    whatItIs: "Liest mit der geräteeigenen Erkennung von Windows Text aus einem Screenshot oder einer Bilddatei. Das läuft vollständig offline und nichts verlässt das Gerät.",
    howTo: [
      "Ein Klick auf den Texterkennungs-Button {icon:ocr} liest einen Screenshot, ein Rechtsklick eine Bilddatei oder das Bild in der Zwischenablage.",
      "Das Ergebnis prüfen und anschließend kopieren oder „Als Prompt anlegen“ wählen.",
    ],
    whatHappens:
      "Die Erkennung läuft vollständig auf dem Gerät über die eigene Erkennungs-Engine von Windows. Der Ergebnisdialog kann den Text automatisch kopieren und getrennte Zeilen wieder zu Absätzen verbinden; beides lässt sich separat ein- und ausschalten. Fehlt ein Sprachpaket, bietet eine Meldung einen Button zum selben Dialog wie bei der Spracheingabe; siehe „Sprachpakete“.",
    settings: ["Texterkennung, Ergebnis automatisch kopieren, Zeilen verbinden, Erkennungssprache: Expertenmenü → Aufnehmen → Texterkennung"],
  },
  {
    section: "capture",
    title: "Farbpipette & Auswahlverlauf",
    id: "colorPicker",
    whatItIs: "Die Farbpipette liest jeden Bildschirmpixel als Hex, RGB oder HSL aus.",
    howTo: [
      "Auf das Farbpipetten-Symbol in der Eingabeleiste klicken.",
      "Die Lupe zum gewünschten Pixel bewegen; scrollen oder Plus/Minus zum Zoomen nutzen.",
      "Klick kopiert die Farbe; Rechtsklick auf das Farbpipetten-Symbol öffnet die letzten paar Auswahlen erneut.",
    ],
    whatHappens:
      "Es wird nie automatisch etwas in einer Kachel gespeichert; eine Auswahl landet nur in der Zwischenablage. Der Auswahlverlauf hält die letzten paar Farben und übersteht einen Neustart, begrenzt durch eine eigene Einstellung.",
    settings: ["Farbpipette, Zoom, Format, Länge des Auswahlverlaufs: Expertenmenü → Aufnehmen → Farbpipette"],
    tip: "Farbformat (Hex, RGB oder HSL) im Hinweis wählen, der direkt nach der Auswahl erscheint.",
  },
  {
    section: "tiles",
    title: "Kachel-Verhalten & -Aussehen",
    whatItIs: "Diese Einstellungen regeln, wie eine Kachel auf die Maus reagiert und wie sie aussieht.",
    howTo: [
      "Rechtsklick auf eine Kachel für ihr Menü: Bearbeiten, Schwebeknopf anzeigen, in dieser Ansicht ausblenden, Löschen und mehr.",
      "Zwei schnelle Rechtsklicks auf eine Kachel öffnen direkt ihren Editor.",
      "Strg+Klick auf eine Kachel wählt sie aus; solange du auswählst, zeigt jede Kachel ihr Kästchen.",
      "Eine Kachel auf eine beliebige Rasterzelle ziehen; auf einer besetzten Zelle loslassen, um zu tauschen.",
      "Hover-Lift, Schatten, Badges und ähnliche Optiken im Expertenmenü einschalten.",
      "Dort einen Kachelstil wählen: fett, Großbuchstaben, Monospace, kursiv, Namen mit Schatten, kompakt oder Farbverlauf.",
    ],
    whatHappens: "Das sind nur Interaktion und Optik; nichts davon ändert, was eine Kachel kopiert.",
    settings: [
      "Kachel-Menü: Expertenmenü → Kacheln → Kacheln",
      "Abblenden bis zum Überfahren, Anheben beim Überfahren: Expertenmenü → Kacheln → Kacheln",
      "Typ-Badges, Schatten, abgerundete Ecken, Kachelstil (fett, Großbuchstaben, Monospace, kursiv, Namen mit Schatten, kompakt, Farbverlauf): Expertenmenü → Kacheln → Kachel-Aussehen",
    ],
  },
  {
    section: "tiles",
    title: "Medien",
    whatItIs: "Diese Einstellungen betreffen Kacheln, die ein Video oder Bild tragen.",
    howTo: [
      "Ein Video oder Bild an eine Kachel anhängen: Dateianhang, Einfügen oder Ziehen und Ablegen.",
      "Wiedergabe und privatsphärefreundliche Optiken im Expertenmenü anpassen.",
    ],
    whatHappens: "Video-Einstellungen (Autoplay, Stumm, Schleife, Lautstärke) gelten für jede Video-Kachel; Unschärfe ändert nur das Aussehen, nie den kopierten Inhalt. Bibliothek und Kopierverlauf zeigen außerdem die Länge eines Videos auf dem Vorschaubild sowie Auflösung und Dateigröße in der Kurzhilfe; das Hauptraster zeigt keins von beidem.",
    settings: ["Video-Steuerung, Autoplay und Schleife, Stumm, Standard-Videolautstärke: Expertenmenü → Kacheln → Medien", "Medien bis zum Überfahren weichzeichnen: Expertenmenü → System & Daten → Datenschutz", "Akzentrahmen und abgerundete Ecken um Medien: Expertenmenü → Kacheln → Medien", "Dauer/Auflösung/Größe in Bibliothek und Kopierverlauf: Expertenmenü → Kacheln → Medien"],
  },
  {
    section: "tiles",
    title: "Favoriten",
    whatItIs: "Ein Stern markiert eine Kachel als Favorit für schnellen späteren Zugriff.",
    howTo: ["„Zu Favoriten hinzufügen“ im Rechtsklickmenü einer Kachel oder den Stern in der Bibliothek nutzen.", "Eine Favoriten-Kachel zeigt oben rechts einen kleinen Stern.", "In der Bibliothek mit dem Stern-Filter nur Favoriten anzeigen."],
    whatHappens: "Markierte Prompts lassen sich in der Bibliothek mit dem Stern-Filter herausfiltern.",
    settings: ["Stern-Markierung auf Kacheln: Expertenmenü → Kacheln → Kacheln"],
  },
  {
    section: "tiles",
    title: "Kurzinfos",
    whatItIs: "Das Überfahren einer Kachel mit der Maus zeigt die ersten 600 Zeichen ihres Textes, ihre Länge und eine eventuelle private Notiz.",
    howTo: ["Über eine Kachel fahren und einen Moment warten."],
    whatHappens: "Die Kurzinfo blendet sich nach 15 Sekunden selbst aus, auch wenn die Maus stehen bleibt.",
    settings: ["Kurzinfos beim Überfahren anzeigen: Einstellungen → Aussehen", "Notiz in der Kachel-Kurzinfo: Expertenmenü, Gruppe „Editor“ unter „Funktionen“"],
  },
  {
    id: "appearanceThemes",
    section: "appearance",
    title: "Aussehen & Designs",
    whatItIs: "Sieben integrierte Designs decken System, Hell, Dunkel und vier Akzent-Varianten ab: Programmierer, Neon-Violett, Ozean und Cyberpunk.",
    howTo: ["Ein Design in den Einstellungen wählen.", "Den Design-Editor, sobald aktiviert, öffnen, um Akzent und Hintergrund eines Designs zu ändern und ein eigenes zu speichern."],
    whatHappens: "\"System\" folgt live der Hell-/Dunkel-Einstellung des Betriebssystems. Ein benutzerdefiniertes Design wird separat gespeichert; das integrierte, auf dem es basierte, bleibt unangetastet.",
    settings: [
      "Design-Wahl: Einstellungen",
      "Design-Editor: Einstellungen → Design → „Eigenes Design…“",
      "Eigene Designs ein oder aus: Expertenmenü → Aussehen → Visuell",
      "Milchige Dialoge, versteckte Scrollbalken: Expertenmenü → Aussehen → Visuell",
    ],
    tip: "Ist „Eigene Designs“ ausgeschaltet, verschwindet auch der Eintrag „Eigenes Design…“ aus der Design-Auswahl.",
  },
  {
    section: "appearance",
    title: "Design-Editor",
    whatItIs: "Der Design-Editor ändert Akzentfarbe und Hintergrund eines beliebigen integrierten Designs und speichert das Ergebnis als neues Design.",
    howTo: [
      "Die Einstellungen öffnen und in der Design-Auswahl „Eigenes Design…“ wählen.",
      "„Eigene Designs“ muss an sein.",
      "Ein Basis-Design wählen, Akzent und Hintergrund ändern und unter neuem Namen speichern.",
    ],
    whatHappens: "Ein benutzerdefiniertes Design erscheint in der regulären Design-Auswahl neben den integrierten; sein Löschen betrifft nicht das Design, auf dem es basierte.",
    settings: [],
  },
  {
    section: "appearance",
    title: "Skalierung & Zoom",
    whatItIs: "Eine Größeneinstellung skaliert die ganze Oberfläche.",
    howTo: ["Einstellungen öffnen und die Größe der Oberfläche finden.", "Eine größere oder kleinere Stufe wählen."],
    whatHappens: "Hauptfenster und Dialoge werden gemeinsam größer oder kleiner. Die kleinen eigenen Fenster, etwa Schwebeknöpfe und der Schnellstarter, behalten ihre Größe.",
    settings: ["Größe der Oberfläche: Einstellungen"],
  },
  {
    id: "librarySearch",
    section: "library",
    title: "Bibliothek & Suche",
    whatItIs: "Die Bibliothek listet jede Kachel als durchsuchbare, filterbare Liste, anders als das Raster, das nur zeigt, was passt.",
    howTo: [
      "Klick auf den Bibliothek-Button {icon:library} in der Werkzeugleiste öffnet sie.",
      "Tippen zum Suchen, oder die Liste mit dem Typfilter eingrenzen.",
      "Klick auf eine Zeile zum Kopieren.",
      "Das Häkchen „Nach dem Kopieren schließen“ neben dem Suchfeld entscheidet, ob Kopieren die Bibliothek schließt.",
      "Per Rechtsklick eine Zeile bearbeiten, duplizieren oder löschen, oder die Zeile auf das Raster ziehen.",
      "Tags vergibst du im Editor, oder für mehrere Zeilen über „Auswählen“.",
      "Eine Suche mit dem Lesezeichen-Button im Feld anheften; sie bleibt dann oben in den letzten Suchen.",
      "Zwei Zeilen auswählen und in der Auswahlleiste „Vergleichen“ klicken, um beide nebeneinander mit markierten Unterschieden zu sehen.",
    ],
    whatHappens:
      "Im Vergleich lässt sich der Text einer Seite in die andere übernehmen. Eine optionale Einstellung liest Text aus angehängten Bildern, damit die Suche ihn auch findet; ein Treffer nur dort trägt die Kennzeichnung „im Bild gefunden“. Dieser Text wird nie angezeigt, exportiert oder synchronisiert, und seine Länge ist begrenzt. Wird das Bild entfernt oder ersetzt, ist er weg; das Ausschalten der Einstellung entfernt ihn aus jeder Kachel, auch im Papierkorb.",
    settings: ["Unscharfe Suche, Typfilter, letzte Suchen, Fokus beim Öffnen, Einträge je Suchliste (Bibliothek, Alles durchsuchen, Schnellstarter), Text in angehängten Bildern für die Suche erfassen: Expertenmenü → Bibliothek & Kopierverlauf → Suche", "Clevere Sortierung, Mehrfachauswahl für Stapelaktionen, Bild- und Video-Vorschau in den Zeilen: Expertenmenü → Bibliothek & Kopierverlauf → Anzeige"],
  },
  {
    section: "library",
    title: "Alles durchsuchen",
    whatItIs: "Ein Suchfeld für Kacheln, Kopierverlauf, Anhänge, Ansichten, Einstellungen und diese Hilfe, alles auf einmal.",
    howTo: [
      "Auf die Lupe in der Werkzeugleiste klicken oder Strg+K drücken.",
      "Mindestens zwei Zeichen tippen; die Treffer erscheinen in Gruppen.",
      "Die Auswahl unter dem Feld beschränkt die Suche auf eine Art, zum Beispiel nur Einstellungen.",
      "Mit den Pfeiltasten wählen und Enter drücken, oder einen Treffer anklicken.",
    ],
    whatHappens:
      "Enter tut, was zum Treffer passt: Es kopiert eine Kachel oder einen Eintrag im Kopierverlauf, öffnet einen Anhang, wechselt in eine Ansicht, öffnet und markiert eine Einstellung oder öffnet den Hilfeartikel. Jede Gruppe zeigt einige Treffer und ein „… weitere anzeigen“. Ist das Feld leer, werden die letzten Suchen angeboten. ESC, ein Klick daneben oder die Lupe schließt es wieder.",
    settings: ["Alles durchsuchen: Expertenmenü → Bibliothek & Kopierverlauf → Suche"],
  },
  {
    section: "library",
    title: "Tags",
    whatItIs: "Tags sind Freitext-Etiketten, die Kacheln zugewiesen werden, um die Bibliothek zu filtern.",
    howTo: [
      "Editor einer Kachel öffnen und einen Tag-Namen eintippen, um ihn hinzuzufügen, oder einen vorhandenen wählen.",
      "Die Tag-Filterleiste in der Bibliothek nutzen, um die Liste auf ein oder mehrere Tags einzugrenzen.",
      "Zum Archivieren im Menü einer Kachel „Archivieren“ wählen: sie bekommt den Archiv-Tag und verschwindet aus Raster und Liste, bis du sie wieder anzeigst.",
    ],
    whatHappens: "Umbenennen, Zusammenführen oder Löschen eines Tags in der Tag-Verwaltung wirkt überall dort, wo er genutzt wird, in einem Schritt. Das Archiv ist ein gewöhnlicher Tag mit reserviertem Namen: Eine archivierte Kachel taucht weiterhin in der Suche auf und bleibt in Exporten und Sicherungen, und „Aus dem Archiv holen“ im selben Menü holt sie zurück.",
    settings: ["Archiv-Tag: Expertenmenü → Bibliothek & Kopierverlauf → Anzeige"],
  },
  {
    section: "library",
    title: "Kopierverlauf",
    whatItIs: "Der Kopierverlauf protokolliert, was wann kopiert wurde, in der App und, wenn eingeschaltet, in anderen Apps.",
    howTo: [
      "Bibliothek öffnen und den Tab Kopierverlauf wählen.",
      "Suchen oder nach Typ filtern, und solange Kopien aus anderen Apps aufgezeichnet werden, auch nach Quelle.",
      "Ein Zeitraum grenzt die zuletzt kopierten Einträge auf heute oder die letzten 7 oder 30 Tage ein.",
      "Eine einzelne Zeile löschen oder den gesamten Kopierverlauf leeren.",
    ],
    whatHappens: "Älterer Kopierverlauf als die Aufbewahrungs-Einstellung wird automatisch gelöscht (bei einer neuen Installation 30 Tage, einstellbar, 0 setzt keine Zeitgrenze). Unabhängig davon bleiben nur die neuesten Einträge: standardmäßig 100, einstellbar unter „Einträge im Kopierverlauf“. Der Kopierverlauf ist eine Liste. Das Sortierfeld wechselt zwischen Neueste zuerst, Älteste zuerst, Am häufigsten (die 20 häufigsten) und Nach Prompt gruppiert. Gruppiert zeigt eine Zeile pro Prompt (ihre letzte Kopie) statt jedes einzelnen Ereignisses.",
    settings: ["Aufbewahrungsdauer: Expertenmenü → Bibliothek & Kopierverlauf → Kopierverlauf", "Einen Eintrag überspringen, der die Kopie davor wiederholt: Expertenmenü → Bibliothek & Kopierverlauf → Kopierverlauf"],
  },
  {
    section: "library",
    title: "Kopien aus anderen Apps",
    whatItIs:
      "Eingeschaltet nimmt der Kopierverlauf auch Text auf, der irgendwo im System kopiert wurde, markiert als anderswo kopiert.",
    howTo: [
      "„Kopien aus anderen Apps aufnehmen“ im Expertenmenü einschalten.",
      "Text wie gewohnt irgendwo im System kopieren.",
      "Bibliothek → Kopierverlauf öffnen, den Herkunftsfilter auf „Anderswo“ stellen und nützliche Einträge als Kacheln speichern.",
    ],
    whatHappens:
      "Es wird nichts überwacht, bis die Funktion eingeschaltet ist. Kopien unter der Mindestlänge werden ignoriert, und die ältesten dieser Einträge fallen weg, sobald sie ihre Obergrenze überschreiten. Eine Kopie, die wie ein Passwort aussieht, landet nie unter den Kopien aus anderen Apps. Als Passwort gilt eine Zeile ohne Leerzeichen mit gemischten Buchstaben, Ziffern und Zeichen; das ist eine Schätzung, die im Zweifel lieber überspringt. Beim Ausschalten fragt die App, ob das Gesammelte behalten oder gelöscht werden soll; wer die Frage schließt, behält es. Nach dem Leeren der Kopien aus anderen Apps bietet die Meldung einen Rückgängig-Button.",
    settings: ["Mindestlänge, Obergrenze: Expertenmenü → Bibliothek & Kopierverlauf → Kopierverlauf"],
  },
  {
    section: "system",
    title: "System",
    whatItIs: "System-Einstellungen betreffen das Verhalten der ganzen App, nicht einer einzelnen Kachel.",
    howTo: ["Die System-Gruppe des Expertenmenüs für Daten-Ordner, Fortschritt am Taskleistensymbol und den Download der Video-Werkzeuge öffnen."],
    whatHappens:
      "Die Update-Suche unter Einstellungen → System installiert nie etwas, ohne vorher zu fragen. Ein Wechsel des Daten-Ordners verschiebt die bestehende Datenbank dorthin. Lange Aufgaben können das Taskleistensymbol als Fortschrittsbalken füllen; Videoexport und Download der Video-Werkzeuge zeigen auch die Restzeit.",
    settings: [
      "Daten-Ordner, Fortschritt am Taskleistensymbol, Download der Video-Werkzeuge: Expertenmenü → System & Daten → System",
    ],
  },
  {
    section: "system",
    title: "Werkzeugleiste",
    whatItIs: "Die Werkzeugleiste bestimmt, welche Buttons die obere Leiste und die Eingabeleiste zeigen.",
    howTo: [
      "Rechtsklick auf die obere Leiste blendet ihre Buttons ein oder aus; die Funktionen selbst schaltet das Expertenmenü.",
      "Obere Leiste oder Eingabeleiste ausblenden: Rechtsklick auf das Zahnrad oder die obere Leiste.",
    ],
    whatHappens: "Das Ausblenden eines Buttons blendet ihn nur aus; die Funktion dahinter läuft weiter über ihr eigenes Tastenkürzel oder ihren Menüeintrag.",
    settings: [
      "Bibliotheks-Button in der oberen Leiste und Doppelklick auf die Leisten-Buttons: Expertenmenü → System & Daten → System; Logo, Titel und Leisten-Buttons: Rechtsklick auf die obere Leiste.",
      "Schnelle Rastergrößen-Steuerung und sie erst beim Überfahren zeigen, mehrere Ansichten: Expertenmenü → Funktionen → Ansichten und Schnellraster",
    ],
  },
  {
    section: "system",
    title: "Datenschutz",
    whatItIs: "Diese Einstellungen halten den Inhalt dieses Fensters aus Screenshots, Screen-Shares und dem Blick von Passanten heraus.",
    howTo: [
      "Bei Bedarf Unschärfe für Medien im Expertenmenü aktivieren.",
    ],
    whatHappens:
      "Ist „Screenshots von {app} erlauben“ ausgeschaltet, ist das Fenster für Screenshot- und Aufnahme-Apps unsichtbar, auch für die eigenen. Bleibt eine Aufnahme also leer, zuerst diesen Schalter prüfen. Ein einzelner Prompt kann außerdem als vertraulich markiert werden; siehe „Vertrauliche Prompts“.",
    settings: [
      "Screenshots von {app} erlauben, Medien bis zum Überfahren weichzeichnen: Expertenmenü → System & Daten → Datenschutz",
      "Einen Prompt als vertraulich markieren, Sperr-Zeit des Tresors: Expertenmenü → System & Daten → Datenschutz",
    ],
  },
  {
    id: "confidentialTiles",
    section: "system",
    title: "Vertrauliche Prompts",
    whatItIs: "Ein vertraulicher Prompt hält seinen Text verschlüsselt, mit einem Tresor-Passwort, das nur der Besitzer kennt.",
    howTo: [
      "Vertrauliche Prompts im Expertenmenü einschalten.",
      "Im Editor einer Kachel \"Vertraulich\" anhaken und speichern.",
      "Beim ersten Mal ein Tresor-Passwort festlegen und die angebotene Wiederherstellungsdatei speichern.",
      "Danach das Passwort eingeben, um diese Prompts zu sehen oder zu kopieren.",
      "Nach 15 Minuten werden sie wieder gesperrt (einstellbar, 0 lässt sie bis zum Beenden offen).",
    ],
    whatHappens:
      "Das Passwort wird nie gespeichert. Wer es vergisst, verliert diese Prompts endgültig, außer die Wiederherstellungsdatei wurde gespeichert: „Mit Wiederherstellungsdatei entsperren“ im Passwortdialog setzt damit ein neues Passwort. Eine neue Datei lässt sich jederzeit auf der Seite „Sicherungen“ speichern; sie ersetzt die alte auf diesem PC, ältere Sicherungen öffnen weiter mit dem Passwort oder der Datei, mit denen sie entstanden sind. „Tresorschlüssel erneuern“ auf der Seite „Sicherungen“ verschlüsselt alles neu, mit neuem Schlüssel und neuer Wiederherstellungsdatei. Danach öffnen nur noch dein Passwort (ein neues, falls das alte zu kurz war) und die neue Datei den Tresor dieses PCs. Frühere Sicherungen öffnen weiter mit den alten, und wer eine davon wiederherstellt, holt den alten Tresor zurück: lösche sie, falls jemand anderes das alte Geheimnis kennen könnte. Ein JSON-Export mit vertraulichen Prompts fragt, ob sie verschlüsselt bleiben oder weggelassen werden; CSV und TXT lassen sie immer weg. Sie werden nie in den Sync-Ordner geschrieben und bekommen nie einen Editor-Entwurf.",
    settings: ["Vertrauliche Prompts, Sperre nach wie vielen Minuten: Expertenmenü → System & Daten → Datenschutz"],
    tip: "Das Tresor-Passwort sicher notieren, bevor etwas als vertraulich markiert wird.",
  },
  {
    section: "system",
    title: "Updates & Sicherheit",
    whatItIs: "Eine optionale Prüfung sucht nach einer neueren Version und kommuniziert nur mit dem Update-Server.",
    howTo: [
      "Beim ersten Start auf die Frage nach Updates mit Ja antworten, für eine Benachrichtigung bei neuer Version.",
      "Die App prüft einmal täglich; „Automatisch nach Updates suchen“ in den Einstellungen ausschalten, um die automatischen Prüfungen zu beenden.",
      "Ein angebotenes Update annehmen, um es mit einem Klick herunterzuladen und zu installieren.",
      "Die portable Version und eine Installation für alle Benutzer unter einem Standardkonto öffnen stattdessen die Release-Seite.",
    ],
    whatHappens:
      "Beim ersten Start fragt die App, ob sie nach Updates suchen darf; bis zur Antwort geht sie nie online. Die Update-Prüfung und, falls diese Laufzeit fehlt, ein Download des Microsoft-WebView2-Installers beim ersten Start sind der einzige Netzwerkverkehr, den die App von sich aus startet. Ein heruntergeladenes Update wird vor der Ausführung anhand einer veröffentlichten Prüfsumme verifiziert. Eine fehlende oder falsche Prüfsumme blockiert die Installation. Die installierte und die portable Version bieten dir den einmaligen Download von ffmpeg an, sobald eine Videofunktion es braucht. Der Download startet erst, wenn du zustimmst. Das Fenster Über, neben „Updates suchen“ in den Einstellungen, zeigt Version, Änderungsgeschichte und jeden mitgelieferten Open-Source-Bestandteil mit Lizenz.",
    settings: ["Automatische Update-Prüfung: Einstellungen"],
  },
  {
    section: "system",
    title: "Befehlszeile",
    whatItIs: "Die Programmdatei funktioniert auch als Kommandozeilen-Werkzeug, für Skripte und schnelle Aufgaben, ohne das Fenster zu öffnen.",
    howTo: [
      "Eine Eingabeaufforderung öffnen und die Programmdatei mit --help starten, um jeden Befehl zu sehen.",
      "Kacheln auflisten, lesen, kopieren, anlegen, ändern, löschen und wiederherstellen.",
      "Tags und Ansichten verwalten, suchen, exportieren, importieren und Sicherungen anlegen oder wiederherstellen.",
      "--json für maschinenlesbare Ausgabe anhängen, und --yes an jeden Befehl, der etwas ändert.",
    ],
    whatHappens:
      "Läuft die App bereits, geht der Befehl an sie und ihre Antwort wird ausgegeben; sonst läuft der Befehl allein, ohne Fenster. Es greift immer nur eine Kopie auf die Daten zu. Ohne --yes sagt ein ändernder Befehl nur, was er täte. Ordnerorte, der Tresor, das Sicherungspasswort und das Aufzeichnen von Kopien aus anderen Apps lassen sich hier nicht ändern, nur in der App.",
    settings: [],
  },
  {
    section: "system",
    title: "Demo-Modus",
    whatItIs:
      "Der Demo-Modus schaltet das ganze Fenster auf eine Beispiel-Bibliothek um, damit eine Vorführung oder ein Screenshot nie etwas Echtes zeigt.",
    howTo: [
      "Die App mit dem Argument --demo starten (zum Beispiel über eine Verknüpfung); sie öffnet die Beispiel-Bibliothek.",
      "Alles zeigen oder ausprobieren; eine Markierung bleibt die ganze Zeit sichtbar.",
      "Die App einmal mit --demo-off starten, um zu den eigenen Daten zurückzukehren.",
    ],
    whatHappens:
      "Die Beispiel-Bibliothek wird jedes Mal frisch erzeugt und deckt die meisten Funktionen ab. Sie enthält Kacheln mit und ohne Bild, einen Platzhalter, Tags, einen Favoriten, zwei Ansichten, einen Ordner, einen Anhang und, falls ffmpeg vorhanden ist, ein Video. Die eigenen Daten werden währenddessen nie geöffnet oder geändert. Was im Demo-Modus geändert wurde, wird beim Beenden verworfen. Im Fenster gibt es dafür keinen Schalter, und solange eine andere Instanz der App läuft, wird der Start abgelehnt.",
    settings: [],
  },
  {
    section: "data",
    title: "Wo die Daten liegen",
    whatItIs:
      "Bibliothek und Einstellungen liegen in einer lokalen SQLite-Datenbank plus ihrer kleinen Begleitdatei; angehängte Dateien, Aufnahmen und Sicherungen liegen in Ordnern daneben.",
    howTo: [
      "Installiert: der Daten-Ordner liegt unter AppData, im Expertenmenü einsehbar und änderbar.",
      "Portabel: der Daten-Ordner liegt direkt neben der exe, sodass alles auf einen USB-Stick passt.",
    ],
    whatHappens:
      "Eine portable Version mit leerer Bibliothek, die eine installierte findet, bietet an, deren Daten zu kopieren; die installierten Daten bleiben, wo sie sind. Umgekehrt wird nichts erkannt: nutze dafür „Sicherung exportieren“ und „Sicherung importieren“ auf der Seite „Sicherungen“. Zeigt der Daten-Ordner auf einen Cloud-synchronisierten Ordner, erscheint eine Warnung, bei jedem Start erneut, solange er dort bleibt, und eine kleine Sperrdatei hält dann fest, welcher PC die Datenbank nutzt. Ein anderer PC, der eine frische Sperre findet, öffnet alles nur lesend und zeigt das in einem Banner; eine Sperre, die länger niemand erneuert hat, wird übernommen.",
    settings: ["Daten-Ordner: Expertenmenü → System & Daten → System"],
  },
  {
    id: "backupManager",
    section: "data",
    title: "Sicherungen",
    whatItIs: "Die Seite „Sicherungen“ erstellt verschlüsselte, komprimierte Snapshots der gesamten Bibliothek und Einstellungen.",
    howTo: [
      "„Sicherungen“ in den Einstellungen öffnen.",
      "Automatische Sicherungen unter „Zeitplan“ einstellen und unter „Sicherungen behalten“ die Anzahl festlegen, oder manuell eine erstellen.",
      "Der Überblick zeigt neueste und nächste Sicherung, Anzahl und Größe.",
      "Dort stehen auch „Jetzt sichern“, „Im Explorer öffnen“, „Sicherung exportieren“ und „Sicherung importieren“.",
      "Aus der Liste im Bereich „Sicherungen“ wiederherstellen und dabei nur Daten, nur Einstellungen oder beides wählen.",
      "Unter „Windows-Konto“ speichert „Für anderen PC sichern“ eine passwortgeschützte Datei für eine Windows-Neuinstallation oder einen anderen PC.",
    ],
    whatHappens:
      "Aufbewahrungsstufen (täglich, wöchentlich, monatlich, jährlich) dünnen ältere Snapshots automatisch aus. Dieselbe Seite enthält einen Speicherüberblick, was auf der Festplatte wie viel Platz belegt. Je eine Zeile pro Art aufbewahrter Daten (Papierkorb, Kopierverlauf, Kopien aus anderen Apps, Aufnahmen, temporäre Exporte, Bearbeitungsstände) zeigt Größe und Aufbewahrung. Die Aufbewahrung lässt sich direkt dort ändern, ein Button räumt sofort auf. Jeder Snapshot kann seinen Inhalt zeigen: Anzahlen, die jüngste Änderung, die erstellende Version und jede enthaltene Kachel, durchsuchbar und sortierbar. Einzelne Kacheln lassen sich nicht gezielt wiederherstellen, nur alle Daten, alle Einstellungen oder beides. Eine lange Sicherungsliste klappt nach Monaten zusammen; ein offener Monat zeigt seine drei neuesten Snapshots, ein Button zeigt die übrigen. Deine Daten sind an dein Windows-Konto gebunden: Nach einer Windows-Neuinstallation oder auf einem anderen PC lässt sich nur eine exportierte Sicherung öffnen; ohne Sicherungspasswort wird zuerst eines abgefragt.",
    settings: [
      "Intervall, Aufbewahrungsstufen, Passwort, Wiederherstellungsumfang: Sicherungen (eine Seite der Einstellungen)",
    ],
  },
  {
    id: "importExport",
    section: "data",
    title: "Import & Export",
    whatItIs: "Ein CSV-, TXT- oder JSON-Export enthält nur die Prompts; eine vollständige Sicherungsdatei enthält auch Einstellungen und Layout.",
    howTo: [
      "In den Einstellungen unter Daten auf Importieren oder Exportieren klicken.",
      "„Exportieren…“ öffnet den Speichern-Dialog, dort wählst du das Format als Dateityp (JSON behält am meisten).",
      "Ein Import aus einer Datei zeigt zuerst je Eintrag den Namen und ob du ihn schon hast.",
      "Eine vollständige Sicherung wird unter „Sicherungen“ wiederhergestellt.",
      "Zum tatsächlichen Import bestätigen, oder abbrechen, wodurch sich nichts ändert.",
      "„Importieren“ → „Aus Ordner…“ in den Einstellungen macht aus einem Ordner mit .md- oder .txt-Dateien Kacheln, eine pro Datei.",
      "Vorher zeigt eine Vorschau jede Datei mit einem Häkchen.",
    ],
    whatHappens: "CSV, TXT und JSON enthalten je Prompt Name, Rotationstexte, Tags, Notiz, Farbe und Bild; eine angehängte Datei steht nur als Pfad darin. Nur JSON behält auch Favoriten und vertrauliche Prompts, letztere ohne ihr Bild. Tastenkürzel, Layout und Einstellungen stecken in keinem der drei; dafür brauchst du eine vollständige Sicherung. Ausfüll- und Auswahl-Platzhalter stehen mit dem zuletzt eingegebenen Wert darin, sonst mit ihrem Standardwert, sonst leer; automatische wie {?@date} bleiben stehen. Nur eine vollständige Sicherung behält deine Platzhalter. Der Import erkennt das Format an der Dateiendung. Ein Ordner-Import liest nur: Nichts wird verschoben oder gelöscht. Der Dateiname wird zum Namen, jeder Unterordner zum Tag, und eine unlesbare Datei erscheint ausgegraut mit dem Grund.",
    settings: [
      "Tiefe und Dateigrenze des Ordner-Imports: Expertenmenü → System & Daten → Daten & Wartung",
    ],
  },
  {
    section: "data",
    title: "Markdown-Ordner-Sync",
    whatItIs:
      "Der Ordner-Sync spiegelt jede Text-Kachel als eigene lesbare Markdown-Datei in einem gewählten Ordner.",
    howTo: [
      "Im Expertenmenü einschalten und einen Ordner wählen.",
      "Eine Kachel normal bearbeiten, oder ihre Markdown-Datei direkt bearbeiten; beide Richtungen bleiben synchron.",
    ],
    whatHappens:
      "Die Markdown-Dateien sind Klartext: Wer Zugriff auf den Ordner hat, kann sie lesen, also gehören sensible Kacheln nicht in einen geteilten oder Cloud-Ordner. Ein vertraulicher Prompt wird nie dorthin geschrieben, und eine Datei ändert nie einen. Eine Kachel mit angehängter Datei, Bild oder PDF wird als Verweis auf ihren Pfad synchronisiert, ein anderer PC braucht also denselben Pfad. Der Dateiname ist die feste Kennung der Kachel: Eine von Hand umbenannte Datei ergibt eine zweite Kachel. Eine gelöschte Datei löscht ihre Kachel nicht (sie wird im nächsten Durchlauf neu geschrieben); eine gelöschte Kachel nimmt ihre Datei mit und landet auf jedem anderen PC mit demselben Ordner im Papierkorb. Wurden beide Seiten geändert, gewinnt eine, und der unterlegene Text bleibt als Version oder als Konfliktkopie neben der Datei erhalten. Dateien, die diese App nicht geschrieben hat, werden nie geändert oder gelöscht, und eine Datei über 8 MB wird übersprungen. Ein Ordnerwechsel fragt, ob der alte Ordner gelöscht werden soll; entfernt wird nur, was diese App geschrieben hat, und nichts, wenn etwas Fremdes darin liegt.",
    settings: ["Markdown-Ordner, Sync-Ordner: Expertenmenü → System & Daten → Daten & Wartung"],
  },
  {
    id: "trash",
    section: "data",
    title: "Papierkorb & Kacheln wiederherstellen",
    whatItIs: "Eine gelöschte Kachel wandert zuerst in den Papierkorb, nicht direkt in die endgültige Löschung.",
    howTo: [
      "Eine Kachel wie gewohnt löschen: sie landet im Papierkorb, Rückgängig holt sie zurück.",
      "Den Papierkorb aus der Daten-Gruppe des Expertenmenüs öffnen.",
      "Eine Kachel dort wiederherstellen oder sie durch die Aufbewahrungsdauer automatisch löschen lassen.",
    ],
    whatHappens:
      "Die Aufbewahrungsdauer wird in Tagen festgelegt; null bedeutet für immer behalten. Das Wiederherstellen setzt die Kachel in die erste freie Zelle der aktiven Ansicht, nicht zwingend in die ursprüngliche Ansicht oder Zelle. Auch ihr Tastenkürzel kommt zurück, sofern die Kombination inzwischen nicht anderweitig belegt ist. Schwebeknopf und Ordner-Mitgliedschaft kommen nicht zurück; die richtest du neu ein.",
    settings: ["Papierkorb-Aufbewahrung: Expertenmenü → System & Daten → Daten & Wartung"],
  },
  {
    section: "data",
    title: "Rückgängig-Button",
    whatItIs: "Einige Aktionen außerhalb des Papierkorbs bieten direkt in ihrer Bestätigungsmeldung ein einstufiges Rückgängig.",
    howTo: [
      "Eine Ansicht löschen, den Kopierverlauf leeren, einen Tag löschen oder mehrere Einträge auf einmal löschen oder taggen.",
      "In der erscheinenden Meldung auf Rückgängig klicken.",
    ],
    whatHappens:
      "Nur die letzte Aktion lässt sich zurücknehmen; eine neuere ersetzt sie, und der Button verschwindet nach ein paar Sekunden mit der Meldung.",
    settings: [],
  },
  {
    section: "data",
    title: "Duplikat-Finder",
    whatItIs: "Der Duplikat-Finder markiert textlich sehr ähnliche Kacheln, ohne selbst etwas zu löschen.",
    howTo: [
      "In der Bibliothek auf „Duplikate finden“ klicken.",
      "Jedes markierte Paar Seite an Seite prüfen.",
      "Eine Kachel behalten, oder das Paar als kein Duplikat markieren, damit es nicht erneut markiert wird.",
    ],
    whatHappens:
      "Der Abgleich vergleicht den Haupttext jeder Kachel (oder ihren Namen, falls sie keinen Text hat) nach Ähnlichkeit, nicht nach exakter Übereinstimmung; der Schwellenwert steuert, wie nah als nah genug gilt. Eine Kachel mit Rotation wird nur nach ihrem ersten Text verglichen. Der einzige Zugang ist der Button „Duplikate finden“ in der Bibliothek; das Expertenmenü enthält den Schalter, die Prüfung nach einem Import und die Schwelle.",
    settings: ["Duplikat-Finder, Ähnlichkeitsschwelle: Expertenmenü → System & Daten → Daten & Wartung"],
  },
  {
    section: "data",
    title: "Nutzungsstatistik",
    whatItIs: "Ein kleines Fenster mit vier Kennzahlen für einen wählbaren Zeitraum: Prompts, Kopien im Zeitraum, nie genutzt und Favoriten. Darunter folgen ein Diagramm der Kopien (je Tag, Woche oder Monat, je nach Zeitraum), die meist- und nie genutzten Prompts und die meistgenutzten Werkzeuge.",
    howTo: [
      "Im Expertenmenü unter „Daten & Wartung“ „Statistik anzeigen“ einschalten.",
      "Einstellungen öffnen und „Nutzungsstatistik“ anklicken.",
      "Den Zeitraum wählen: letzte 7 Tage, letzte 30 Tage, letzte 12 Monate oder gesamte Zeit.",
      "Wählen, wie viele Prompts die Liste der meistgenutzten zeigt: 5, 10 oder 20.",
      "Einen nie genutzten Prompt anklicken, um ihn in der Bibliothek zu finden.",
    ],
    whatHappens:
      "Alles bleibt auf diesem PC. Der Export-Button speichert die vollständigen Zahlen samt Tageswerten und Werkzeugnutzung als CSV, TXT oder JSON. Die meistgenutzten Werkzeuge gelten für die gesamte Zeit; gezählt wird nur, solange die Statistik eingeschaltet ist.",
    settings: [],
  },
  {
    section: "data",
    title: "Datenwartung",
    whatItIs: "Die Datenwartung bündelt Wartungswerkzeuge im Expertenmenü.",
    howTo: [
      "Im Expertenmenü unter System & Daten die Gruppe Daten & Wartung öffnen.",
      "Von dort den Papierkorb öffnen, nur die Einstellungen exportieren oder importieren, oder „Letzte Meldungen“ öffnen.",
    ],
    whatHappens:
      "„Letzte Meldungen“ hält eine kurze Liste der Fehlermeldungen fest, die nur kurz erschienen, jeweils mit Zeit; die kopierte Liste nennt auch den Ort. Die Liste lässt sich in ihrem Fenster kopieren oder leeren. Die Einstellungen allein lassen sich in eine Datei speichern und wieder laden. Vor einem Zurücksetzen oder Alles-Löschen legt die App zuerst eine Sicherung an; klappt das nicht, fragt sie, ob es trotzdem weitergehen soll. Nach dem Löschen aller Daten bleibt die Bibliothek im Sicherungsordner, bis du sie dort löschst.",
    settings: [
      "Papierkorb-Aufbewahrung, letzte Meldungen, Einstellungen exportieren und importieren: Expertenmenü → System & Daten → Daten & Wartung",
    ],
  },
];
