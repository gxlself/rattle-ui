# RattleUI

Experimental desktop GUI host for Rattle applications. Early prototype; native Rattle SDK and formal verification are not yet implemented.

Linux / Rust / Tao / Wry. Python counter is a temporary IPC peer.

```sh
cargo run -- python3 examples/counter.py
python3 -m unittest discover -s tests
```

GUI compilation remains unverified.
