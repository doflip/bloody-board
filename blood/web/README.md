# Bloody Board in the browser: a trial

One screen of Bloody Board, the board with its task panel, written in Blood and shown in a browser. It
exists to decide whether a browser UI becomes the beta UI. The GTK app in `../linux` is unchanged.

- `server/`: a native program with `../core`, one SQLite data file and a web server for this computer.
- `ui/`: the page, `pkg/ui` compiled to WebAssembly. It holds no rule about tasks; the core does.
- `page/`: the HTML and CSS, the JavaScript that connects the two, and a patch to `pkg/ui`'s browser host.
- `tests/`: browser, server and measuring scripts for Node, without npm packages.

## Build and run

It needs Blood 0.0.25, `rsync` and `patch`.

    ./build.sh
    target/out/bloody-board-web import /tmp/trial.db ../../samples/sample-data.json
    target/out/bloody-board-web serve /tmp/trial.db target/out/page

`serve` prints a link. Open it in a browser. It works once; the server then prints the next one. Add a
port as the last argument to keep the same address between runs. Ctrl+C stops the server.

There is no default data file. `import` creates the file, `serve` refuses a missing one. Use a copy, not
the data file of an app you rely on.

`BLOOD_WEB_OPT="--opt s" ./build.sh` builds with another optimisation level. The default is `--opt 1`,
because Blood warns that Clang 23.1.5 miscompiles some code at `-O2` and `-O3`.

## Keys

| Key | Does |
| --- | --- |
| Tab, Shift+Tab | next and previous control |
| Arrows, Home, End | move between cards |
| Enter | open the card, or save in a field |
| Ctrl+arrows | move the card |
| N | new task |
| Escape | cancel a drag, close a menu or the panel |

## Test

    ./build.sh check                                        # check, lint and unit tests
    cd tests
    export SCRATCH=/tmp/trial BOARD=/tmp/trial.db           # SCRATCH is an existing empty folder
    node --test page.test.mjs                               # Chromium
    node --test firefox.test.mjs                            # Firefox, short
    node --test server.test.mjs                             # raw requests, two writers, kills
    node big-board.mjs ../../../samples/sample-data.json > /tmp/big.json   # 2,000 tasks, to import
    BIG=/tmp/big.db node measure.mjs                        # sizes, times, memory

`BOARD` must be a new import of the sample. The tests copy it and start their own browsers with new
profiles.

## Who gets in

The server listens on 127.0.0.1 only. The link's ticket is spent for a cookie with the run's key
(HttpOnly, SameSite=Strict). Every request must name this host and port, and every change must come from
this origin. `server/guard.blood` has the rules.

## Known limits

- Search, the list view, history, links, labels, modules, filters and settings are not here. Dim entries
  do nothing.
- A restart makes a new key, so an open page needs the new link. Its unsaved text stays in the page.
- Unsaved text lives only in the page. The browser asks before it closes, but a crash loses it.
- Screen readers get the controls and their names, but no headings, counts or messages.
- Cookies are not separated by port. Another server on 127.0.0.1 that you open in the same browser
  receives this one's cookie.
- A program of your own user can read the data file directly. The key doesn't protect against that.
- In Firefox a field that is longer than its box doesn't scroll along while you type at its end. The End key
  shows the rest.
- Moving a card has no conflict check: the last move wins.
- The page always paints with Canvas 2D. `pkg/ui`'s WebGPU painter is turned off because it was not tested.
