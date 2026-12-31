# Security

## Which versions are mended

Only the newest alpha. Older versions get no fixes; a problem should be tried with the newest one before it is reported.

## How to report

Reports go through GitHub, privately: on the page of the repository **Security**, then **Report a vulnerability**. The problem
does not belong in a public issue. If the button is not there, an issue that only asks for a private way to report, without any
details, is the way.

A report should say:

- which version, and which Windows
- what happens, and the steps that lead to it
- the file that causes it, if there is one and it may be passed on

Passwords and data of other people do not belong in a report. There is no promise of an answer or a fix within a certain time.

## Checking a download

The installers are signed with [minisign](https://jedisct1.github.io/minisign/); the file ending in `.minisig` lies beside each
of them. The program checks this by itself before it installs a new version. By hand:

```
minisign -Vm FratoCAD-0.9.1-en.msi -P RWRdRc1f8Z7r39CULZIY1DnEZTtjoBFG+prjgY4WwNeFo71NWh/koIiF
```

This is not a Windows certificate, so Windows may still warn of an unknown publisher.

## What counts

- **Files** that crash the program, make it use memory or time without limit, run something, or read or write outside
  the chosen place. This covers drawings (`.frato`) and every format that the program reads.
- **The access for AI agents (MCP):** getting in without the key, reaching it from another computer, or reading and writing
  outside the folders that were allowed.
- **The installer and the packages:** changes to the computer that they should not make, or a way to slip in other files.
- **The search for new versions:** a way to have a file started that the project did not sign, or an older version passed off
  as a newer one.

A wrong measure, a wrong list or a joint that does not fit is an ordinary fault, however serious. It belongs in an issue.
