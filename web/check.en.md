## Check a download yourself

Every version has a list of checksums, `SHA256SUMS.txt`, signed with the same key as the updates in the app. The key is not on our server. You need nothing but what Windows, macOS and Linux already have.

1. Download the file, and from the same version below `SHA256SUMS.txt` and `SHA256SUMS.txt.sig`. You need [ghosting-signers.txt](/releases/ghosting-signers.txt) once; it holds our public key. The same one is [in the source](https://github.com/sapph1rer/Ghosting/blob/main/releases/ghosting-signers.txt), so you can compare the two.
2. Check the signature. It has to say *Good "file" signature for ghosting*.
3. Check that the file's SHA-256 is the one on the list.

On Windows, in PowerShell:

```
cmd /c "ssh-keygen -Y verify -f ghosting-signers.txt -I ghosting -n file -s SHA256SUMS.txt.sig < SHA256SUMS.txt"
Get-FileHash .\Ghosting-*.exe
Get-Content .\SHA256SUMS.txt
```

On Linux and macOS:

```
ssh-keygen -Y verify -f ghosting-signers.txt -I ghosting -n file -s SHA256SUMS.txt.sig < SHA256SUMS.txt
shasum -a 256 -c --ignore-missing SHA256SUMS.txt
```

`build.json` says which source a version was built from, and with which tools. Builds aren't reproducible bit by bit yet, so your own build of the same source will have another checksum.
