# Learnings of the viewer

- 2026-12-28. On a Mac the terminal is revoked when the leader of its session ends. A check that starts the program as the leader cannot see how the program left the keys. A small stand-in for the shell has to lead.
- 2026-12-28. macOS sets PENDIN in the flags of the terminal by itself when whole lines come back, and clears it with the next read. A comparison of the keys before and after has to leave that bit out.
- 2026-12-28. The rows of eight as files are quick enough: a page of 950 kB opens in 1.8 seconds in ph, and a page down is seen after 0.12. Going from the end back to the start takes 1.4 seconds, because pictures out of the window are let go and painted again.
- 2026-12-28. A message that names a file has to keep its end. The start of a long path says nothing.
