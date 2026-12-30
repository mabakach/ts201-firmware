# Serielle Konsole

Ohne serielle Konsole geht am Gerät nichts, weil U-Boot kein Netzwerk kann.

## Kabel

USB-TTL-Adapter mit **3,3 V** Pegel (kein RS-232, keine 5 V). Je nach Board-Revision hat JP2 Stifte (V1.02) oder eine Buchsenleiste (V200); Stecker passend wählen.

| JP2 | Signal des NAS | an den Adapter |
|---|---|---|
| Pin 1 | 3,3 V | **nicht verbinden** |
| Pin 2 | GND | GND |
| Pin 4 | TX | RX |
| Pin 6 | RX | TX |

## Lage bei der Buchsenleiste (V200)

Board mit den LEDs nach oben, weisser Stecker CN9 unterhalb von JP2:

    oben:    Pin 5   Pin 3   Pin 1 (3,3 V)
    unten:   Pin 6   Pin 4   Pin 2 (GND)

Alle drei benötigten Anschlüsse liegen in der unteren Reihe. Die Buchsenleiste braucht Stifte am Kabel (Jumper-Kabel Stecker-Stecker).

Mit dem Delock 83787 (3,3 V, Einzeladern): Adapter-Pin 1 (GND) an JP2 Pin 2, Adapter-Pin 5 (RXD) an JP2 Pin 4, Adapter-Pin 4 (TXD) an JP2 Pin 6. VCC, CTS und RTS bleiben frei. Stecken nur bei gezogenem Netzstecker.

Solange das Kabel steckt, lassen sich die Platten nicht einbauen. Für die Arbeit an der Konsole bleiben sie draussen.

## Mac

    brew install picocom c-kermit
    ls /dev/cu.usbserial-*
    picocom -b 115200 --logfile console.log /dev/cu.usbserial-XXXX

115200 Baud, 8N1, keine Flusskontrolle. Beenden mit `Ctrl-A Ctrl-X`.

U-Boot wartet nur eine Sekunde: Enter gedrückt halten, während das Gerät eingeschaltet wird, bis der Prompt `=>` erscheint.

Das Protokoll enthält MAC- und IP-Adressen; vor dem Weitergeben entfernen.
