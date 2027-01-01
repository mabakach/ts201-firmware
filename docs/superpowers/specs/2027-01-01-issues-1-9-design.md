# Design: Issues #1–#9, Firmware 0.3.0

Die Issues auf GitHub sind die Anforderungen. Hier stehen nur die Entscheidungen,
die sie offen liessen. Reihenfolge: #7, #5/#9, #8, #4, #1, #2, #6, #3.

Rahmen für alles: kein JavaScript (CSP `default-src 'none'`), keine Fremd-Crates,
System-Partition 12 MB.

| Issue | Entscheidung |
|---|---|
| #7 | Je Browser: Cookie `lang`, sonst `Accept-Language`, sonst Englisch (mit dem Besitzer geklärt). Dateien `web/lang/<code>.properties`, von `build.rs` eingesammelt: eine neue Datei ergänzt eine Sprache. Seiten schreiben Platzhalter, eingesetzt wird am Ende. Meldungen aus `mdadm` und anderen Programmen bleiben, wie sie kommen. |
| #5, #9 | Kopfzeile: Name und Abmelden in der ersten Zeile; Sprache und Darstellung rutschen auf schmalen Bildschirmen gemeinsam darunter. Prüfung bei 320 px mit einem Browser ohne Gerät. |
| #8 | Footer nur nach der Anmeldung. |
| #4 | Tabellen; jede Aktion ist eine eigene Seite. Löschen fragt nach. |
| #1 | `[group NAME]` mit `members`; in `rw`/`ro` steht `@name`. `apply` löst Gruppen in Benutzer auf, Schreiben gewinnt. Gruppen stehen auf der Seite „Benutzer“. |
| #2 | `/storage/disk/<name>`, aus der Textausgabe von `smartctl`, mit Zeitlimit. |
| #6 | `[time] zone`, Vorgabe `UTC`. Eine Auswahl von Zonen als POSIX-Regel im Code; daraus entsteht `/etc/localtime`. Keine Zeitzonendatenbank im Image. |
| #3 | Karten mit eingebettetem SVG und aktuellen Werten (mit dem Besitzer geklärt). |
