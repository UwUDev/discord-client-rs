# discord_client_network

HTTP and WebSocket clients that look like Discord Phoenix on the wire.

| | Value |
|---|---|
| JA4 (HTTP) | `t13d1011h2_61a7ad8aa9b6_0d308c48d2a3` |
| JA4 (WebSocket, first connection) | `t13d101000_61a7ad8aa9b6_0d308c48d2a3` |
| JA4 (WebSocket, resumed) | `t13d101000_61a7ad8aa9b6_053248755fe4` |
| Akamai HTTP/2 | `2:0;4:2097152;5:16384;6:16384\|5177345\|0\|m,s,a,p` |

JA3 changes on every connection because rustls shuffles the TLS extensions.
Phoenix does the same.

`headers` holds Phoenix's REST and gateway headers, in Phoenix's order.
