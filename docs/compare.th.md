# Ghosting เทียบกับ Signal, Telegram และ LINE

ตรงไหนที่เราดีกว่า ตรงไหนที่เราแพ้ และเมื่อไรที่แอปอื่นเหมาะกับคุณมากกว่า

ตรวจเมื่อ 26 ธันวาคม 2026 ลิงก์ในแต่ละช่องคือหน้าที่เราอ่านมา แอปเปลี่ยนได้เสมอ ถ้าเจอข้อมูลเก่า [บอกเราได้เลย](/th/support/)

## ความเป็นส่วนตัว

| | Ghosting | Signal | Telegram | LINE |
|---|---|---|---|---|
| ใช้อะไรสมัคร | ไม่ต้องใช้อะไร | [เบอร์โทร](https://support.signal.org/hc/en-us/articles/6712070553754-Phone-Number-Privacy-and-Usernames) ส่วนรุ่นเบต้าบน Android มี[แบบเสียเงินที่ไม่ใช้เบอร์](https://support.signal.org/hc/en-us/articles/11197884108826-Phone-Numberless-Registration-for-Android-beta) | [เบอร์มือถือ](https://telegram.org/privacy) | [เบอร์มือถือในไทย ญี่ปุ่น ไต้หวัน เกาหลี และฮ่องกง ที่อื่นใช้บัญชี Apple หรือ Google](https://help.line.me/line/smartphone/sp?contentId=20001192&lang=en) |
| แชทสองคน | เข้ารหัสถึงปลายทางเสมอ | [เข้ารหัสถึงปลายทางเสมอ](https://signal.org/) | [เฉพาะ "แชทลับ" แชทอื่นเปิดได้ด้วยกุญแจที่ Telegram ถืออยู่](https://telegram.org/faq) | [เข้ารหัสถึงปลายทางเมื่อทั้งคู่เปิด Letter Sealing](https://www.lycorp.co.jp/en/privacy-security/security/transparency/encryption-report/2025/) |
| แชทกลุ่ม | เข้ารหัสถึงปลายทางเสมอ | [เข้ารหัสถึงปลายทางเสมอ](https://signal.org/) | [ไม่ได้เข้ารหัสถึงปลายทาง](https://telegram.org/faq) | [เข้ารหัสถึงปลายทาง ไม่เกิน 50 คน](https://www.lycorp.co.jp/en/privacy-security/security/transparency/encryption-report/2025/) |
| โทรกลุ่ม | เข้ารหัสถึงปลายทาง | [เข้ารหัสถึงปลายทาง](https://signal.org/blog/how-to-build-encrypted-group-calls/) | [การโทรประชุมเข้ารหัสถึงปลายทาง](https://core.telegram.org/api/end-to-end/group-calls) | [เข้ารหัสแค่ระหว่างทางถึงเซิร์ฟเวอร์](https://www.lycorp.co.jp/en/privacy-security/security/transparency/encryption-report/2025/) |
| เซิร์ฟเวอร์รู้ไหมว่าใครส่ง | ไม่ได้รับแจ้ง | [ส่วนใหญ่ไม่รู้ ("sealed sender")](https://signal.org/blog/sealed-sender/) | [รู้ เพราะเก็บแชทไว้บนคลาวด์](https://telegram.org/privacy) | [รู้](https://www.lycorp.co.jp/en/privacy-security/line-encryption-whitepaper-ver2.2.pdf) |
| กันคอมพิวเตอร์ควอนตัมในอนาคต | มี | [มี](https://signal.org/blog/spqr/) | ไม่พบข้อมูล | ไม่พบข้อมูล |
| โฆษณา | ไม่มี | [ไม่มี](https://signal.org/) | [มีในช่องสาธารณะ บอต และการค้นหา](https://telegram.org/privacy) | [มี](https://www.lycbiz.com/jp/service/line-ads/) |

## ความเปิดเผย

| | Ghosting | Signal | Telegram | LINE |
|---|---|---|---|---|
| ซอร์สโค้ดของแอป | [เปิด](https://github.com/sapph1rer/Ghosting) | [เปิด](https://github.com/signalapp) | [เปิด](https://telegram.org/faq) | ไม่พบ แต่มี[เอกสารอธิบายการเข้ารหัส](https://www.lycorp.co.jp/en/privacy-security/line-encryption-whitepaper-ver2.2.pdf) |
| ซอร์สโค้ดของเซิร์ฟเวอร์ | [เปิด](https://github.com/sapph1rer/Ghosting) | [เปิด](https://github.com/signalapp/Signal-Server) | [ไม่เปิด](https://telegram.org/faq) | ไม่พบ |
| มีนักวิจัยภายนอกศึกษา | **ยังไม่มี** | [มี](https://eprint.iacr.org/2016/1013) | [มี](https://mtpsym.github.io/) | เรายังไม่ได้ค้นครบ |

## การใช้งาน

| | Ghosting | Signal | Telegram | LINE |
|---|---|---|---|---|
| มือถือ | **Android เท่านั้น** | [Android, iPhone](https://signal.org/download/) | [Android, iPhone](https://telegram.org/faq) | [Android, iPhone](https://help.line.me/line/smartphone/sp?contentId=20001192&lang=en) |
| คอม | **Windows เท่านั้น** | [Windows, Mac, Linux](https://signal.org/download/) | [Windows, Mac, Linux, เว็บ](https://telegram.org/faq) | [Windows, Mac](https://help.line.me/line/desktop/pc?lang=en&contentId=10002433) |
| คนในกลุ่ม | 200 | [1,000](https://support.signal.org/hc/en-us/articles/360007319331-Group-chats) | [200,000](https://telegram.org/faq) | ไม่พบตัวเลขทางการ |
| คนในสายโทรกลุ่ม | **8** | [75](https://support.signal.org/hc/en-us/articles/360052977792-Group-Calling-Voice-or-Video) | [200](https://telegram.org/faq) | ไม่พบตัวเลขทางการ |

## ตรงไหนที่เราแพ้

- **ยังไม่มีคนนอกมาตรวจ** โปรโตคอลของ Signal มีคนศึกษามาหลายปี เราใช้ไลบรารีที่ Signal เผยแพร่ แต่ตัวแอปรอบนอกเป็นของเราและยังใหม่
- **คนใช้ยังน้อย** เพื่อนคุณน่าจะอยู่ในแอปอื่นแล้ว และต้องมาติดตั้งแอปนี้เพิ่ม
- **ไม่มีบน iPhone, Mac และ Linux**
- **โทรกลุ่มเล็ก** ไม่เกินแปดคน และโทรผ่าน Tor ไม่ได้
- **ถ้าเครื่องหลักหายและไม่มีคำลับ 12 คำ บัญชีก็หายไปด้วย** Telegram คืนแชทให้จากคลาวด์ได้ ความสะดวกนั้นเองที่ทำให้เขาเปิดแชทได้
- **ถ้าไม่ผ่าน Google ข้อความบน Android อาจมาช้า** คุณให้ Google ช่วยปลุกแอปด้วยสัญญาณเปล่าได้ ข้อความจะมาทันที แต่ Google จะเห็นว่ามีอะไรมาถึงตอนไหน

## แล้วใช้อันไหนดี

- **Signal** ถ้าอยากได้ความปลอดภัยที่ผ่านการพิสูจน์แล้ว หรือต้องใช้ iPhone และไม่ติดเรื่องเบอร์โทร
- **Telegram** ถ้าอยากได้กลุ่มใหญ่และช่องสาธารณะ ซึ่งไม่ใช่เรื่องลับอยู่แล้ว
- **LINE** ถ้าทุกคนที่คุณต้องคุยอยู่ที่นั่น
- **Ghosting** ถ้าไม่อยากให้เบอร์กับใคร และเพื่อนคุณพร้อมจะย้ายมาด้วยกัน

Signal, Telegram และ LINE เป็นของเจ้าของแต่ละราย ซึ่งไม่ได้ตรวจหรือรับรองหน้านี้
