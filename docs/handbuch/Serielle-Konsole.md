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

## Mac

    brew install picocom c-kermit
    ls /dev/cu.usbserial-*
    picocom -b 115200 --logfile console.log /dev/cu.usbserial-XXXX

115200 Baud, 8N1, keine Flusskontrolle. Beenden mit `Ctrl-A Ctrl-X`.

Das Protokoll enthält MAC- und IP-Adressen; vor dem Weitergeben entfernen.
