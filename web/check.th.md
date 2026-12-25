## ตรวจไฟล์ที่โหลดด้วยตัวเอง

ทุกรุ่นมีรายการ checksum คือ `SHA256SUMS.txt` ที่เซ็นด้วยกุญแจเดียวกับการอัปเดตในแอป กุญแจนี้ไม่ได้อยู่บนเซิร์ฟเวอร์ของเรา ใช้แค่เครื่องมือที่มีอยู่แล้วใน Windows, macOS และ Linux

1. ดาวน์โหลดไฟล์ พร้อม `SHA256SUMS.txt` และ `SHA256SUMS.txt.sig` ของรุ่นเดียวกันด้านล่าง และ [ghosting-signers.txt](/releases/ghosting-signers.txt) ครั้งเดียว ซึ่งเป็นกุญแจสาธารณะของเรา ไฟล์เดียวกันนี้อยู่[ในซอร์สโค้ด](https://github.com/sapph1rer/Ghosting/blob/main/releases/ghosting-signers.txt)ด้วย เอามาเทียบกันได้
2. ตรวจลายเซ็น ต้องขึ้นว่า *Good "file" signature for ghosting*
3. ดูว่า SHA-256 ของไฟล์ตรงกับในรายการ

บน Windows ใช้ PowerShell:

```
cmd /c "ssh-keygen -Y verify -f ghosting-signers.txt -I ghosting -n file -s SHA256SUMS.txt.sig < SHA256SUMS.txt"
Get-FileHash .\Ghosting-*.exe
Get-Content .\SHA256SUMS.txt
```

บน Linux และ macOS:

```
ssh-keygen -Y verify -f ghosting-signers.txt -I ghosting -n file -s SHA256SUMS.txt.sig < SHA256SUMS.txt
shasum -a 256 -c --ignore-missing SHA256SUMS.txt
```

`build.json` บอกว่ารุ่นนั้นสร้างจากซอร์สโค้ดไหนและใช้เครื่องมืออะไร ตอนนี้ยัง build ซ้ำให้ได้ไฟล์ตรงกันทุกบิตไม่ได้ ถ้าคุณ build เองจากซอร์สเดียวกัน checksum จะไม่เท่ากัน
