mod render {
    use super::*;
    use egui_kittest::kittest::Queryable;
    #[test]
    fn shots() {
        let dir = std::path::PathBuf::from(std::env::var("SHOTS").unwrap());
        let art = |n: &str| std::fs::read(std::path::Path::new(&std::env::var("ART").unwrap()).join(n)).unwrap();
        let th = std::env::var("L").unwrap() == "th";
        i18n::set(if th { "th" } else { "en" });
        let t = |a: &'static str, b: &'static str| if th { a } else { b };
        let mut c = Client::create(dir.join("ghosting.db"), "correct horse", "ws://127.0.0.1:1/ws".into(), "PC".into(), false, Box::new(|| {})).unwrap();
        let k = &mut c.core;
        k.set_profile(t("นนท์", "Alex"), None).unwrap();
        let ids: Vec<String> = [("a.jpg", t("มะลิ", "Mia")), ("b.jpg", t("ต้น", "Theo")), ("c.jpg", t("ฟ้า", "Ivy")), ("d.jpg", t("ภูมิ", "Sam"))].iter().map(|(f, n)| {
            let id = engine::chat::Core::new_account("ws://x/ws".into(), "x".into()).me.unwrap();
            k.add_contact(&id, "").ok(); k.demo_face(&id, n, &art(f)); id
        }).collect();
        let [a, b, i, s] = [&ids[0], &ids[1], &ids[2], &ids[3]].map(|x| x.clone());
        let me = k.me.clone().unwrap();
        let x = |s: &str| MsgBody::Text(s.into());
        let trip = k.create_group(t("ทริปเชียงใหม่ 🏔️", "Mountain trip 🏔️").into(), vec![a.clone(), b.clone(), i.clone()]);
        let fam = k.create_group(t("ครอบครัว", "Family").into(), vec![s.clone(), i.clone()]);
        for g in [&trip, &fam] { k.chats.get_mut(g).unwrap().msgs.clear(); }
        k.open_notes();
        // the group
        k.demo_msg(&trip, Some(&i), 34, x(t("เช็กพยากรณ์แล้ว เสาร์นี้ฟ้าเปิดทั้งวัน", "Checked the forecast, clear skies all Saturday")));
        let f = k.demo_file("lake.jpg", &art("lake.jpg"), 0);
        let n = k.demo_msg(&trip, Some(&a), 31, f);
        { let m = &mut k.chats.get_mut(&trip).unwrap().msgs[n]; m.reactions.insert(b.clone(), "❤️".into()); m.reactions.insert(i.clone(), "🔥".into()); m.reactions.insert(me.clone(), "❤️".into()); }
        k.demo_msg(&trip, Some(&b), 28, x(t("สวยมาก ไปดูพระอาทิตย์ขึ้นตรงนี้กัน", "Wow. Let's watch the sunrise from here")));
        let n = k.demo_msg(&trip, None, 26, x(t("เอาเลย เดี๋ยวเราขับรถเอง", "I'm in. I'll drive")));
        k.chats.get_mut(&trip).unwrap().msgs[n].reactions.insert(a.clone(), "🎉".into());
        let mut votes = std::collections::BTreeMap::new();
        for (w, v) in [(&a, 1u8), (&b, 1), (&me, 1), (&i, 0)] { votes.insert(w.clone(), [v].into_iter().collect()); }
        k.demo_msg(&trip, Some(&i), 22, MsgBody::Poll(engine::chat::Poll { question: t("ออกเดินทางกี่โมงดี", "When do we leave?").into(), options: vec!["05:00".into(), "06:30".into(), "08:00".into()], votes, ..Default::default() }));
        k.demo_msg(&trip, None, 18, x(t("งั้นเจอกันหกโมงครึ่ง 🚗", "6:30 it is 🚗")));
        k.chats.get_mut(&trip).unwrap().pinned = true;
        // one to one
        k.demo_msg(&a, Some(&a), 52, x(t("ถึงบ้านแล้วนะ", "Home safe")));
        k.demo_msg(&a, None, 50, x(t("ดีเลย วันนี้สนุกมาก", "Glad to hear. Today was fun")));
        let f = k.demo_file("camp.jpg", &art("camp.jpg"), 0);
        let n = k.demo_msg(&a, Some(&a), 47, f);
        k.chats.get_mut(&a).unwrap().msgs[n].reactions.insert(me.clone(), "😍".into());
        let q = k.chats[&a].msgs[n].id.clone();
        let n = k.demo_msg(&a, None, 45, x(t("รูปนี้ขอไปตั้งเป็นพื้นหลังนะ", "This one is going to be my wallpaper")));
        k.chats.get_mut(&a).unwrap().msgs[n].reply = Some(q);
        let f = k.demo_file("p.jpg", &art("lake.jpg"), 1);
        k.demo_msg(&a, Some(&a), 12, f);
        let f = k.demo_file("p.jpg", &art("lake.jpg"), 2);
        k.demo_msg(&a, Some(&a), 11, f);
        k.demo_msg(&a, Some(&a), 10, x(t("เปิดดูได้แค่ครั้งเดียวนะ 🤫", "You only get one look 🤫")));
        { let c = k.chats.get_mut(&a).unwrap(); c.ttl = Some(604800); c.verified = true; }
        k.demo_msg(&b, None, 95, x(t("ส่งไฟล์ให้แล้วนะ", "Sent you the file")));
        k.demo_msg(&b, Some(&b), 90, x(t("ได้แล้ว ขอบคุณมาก 🙏", "Got it, thank you 🙏")));
        k.demo_msg(&s, Some(&s), 4, x(t("พรุ่งนี้กินข้าวกันไหม", "Lunch tomorrow?")));
        k.chats.get_mut(&s).unwrap().unread = 1;
        k.demo_msg(&fam, Some(&i), 7, x(t("เย็นนี้ทำแกงเขียวหวาน 🍛", "Making curry tonight 🍛")));
        k.demo_msg(&fam, Some(&s), 6, x(t("เผื่อด้วยยย", "Save me some!")));
        k.chats.get_mut(&fam).unwrap().unread = 2;
        k.demo_msg(&i, None, 240, x(t("ไว้คุยกัน", "Talk soon")));
        k.demo_msg(&me, None, 300, x(t("รายการของ: ไฟฉาย เต็นท์ กาแฟ", "Pack: torch, tent, coffee")));
        let f = k.demo_file("camp.jpg", &art("camp.jpg"), 0);
        k.demo_story(&a, 40, f);
        k.demo_story(&i, 75, x(t("ใกล้ถึงวันหยุดแล้ว", "Almost the weekend")));
        k.v2.folders.push(engine::chat::Folder { name: t("งาน", "Work").into(), chats: [b.clone()].into_iter().collect() });
        c.pump();
        for (n, d) in std::mem::take(&mut c.core.files) { std::fs::create_dir_all(c.files_dir()).unwrap(); std::fs::write(c.files_dir().join(n), d).unwrap(); }
        // The profile for the phone's pictures, before anything here changes it.
        std::fs::create_dir_all(dir.join("phone")).unwrap();
        std::fs::copy(dir.join("ghosting.db"), dir.join("phone/ghosting.db")).unwrap();
        c.online = true;
        let mut u = Unlocked::new(c);
        let size = Vec2::new(1180.0, 800.0);
        for (n, light) in [(1, false), (2, false), (3, false), (4, false), (5, true)] {
            { let Unlocked { c, .. } = u; u = Unlocked::new(c); }
            if n == 3 { u.webcam = Some(Webcam { camera: None, live: None, shot: None, looks: 1, failed: false, leaving: None, story: false }); }
            u.open_chat(if n == 1 { trip.clone() } else { a.clone() });
            u.settings_open = n == 4;
            u.form.page = crate::settings::Page::Appearance;
            let mut prefs = Prefs::default();
            let mut ready = false;
            let cell = std::cell::RefCell::new(&mut u);
            let mut h = egui_kittest::Harness::builder().with_step_dt(1.0 / 60.0).with_size(size).with_pixels_per_point(1.5).wgpu().build_ui(|ui| {
                if !ready { theme::setup(ui.ctx()); ui.ctx().set_theme(if light { egui::Theme::Light } else { egui::Theme::Dark }); ready = true; return; }
                cell.borrow_mut().c.online = true;
                cell.borrow_mut().ui(ui, &mut prefs, HelloState { ready: true, on: true, busy: false, lock_off: false });
            });
            h.run_steps(20); std::thread::sleep(Duration::from_millis(700)); h.run_steps(60);
            if n == 3 {
                let shot = pick_shot(&h.ctx, &std::path::Path::new(&std::env::var("ART").unwrap()).join("lake.jpg"));
                cell.borrow_mut().webcam.as_mut().unwrap().shot = shot;
                h.run_steps(5);
                h.query_by_label(tr("Text")).unwrap().click(); h.run_steps(5);
                h.event(egui::Event::Text(t("เช้านี้ที่ดอย", "good morning").into())); h.run_steps(10);
                let c = size / 2.0 - vec2(0.0, 60.0);
                macro_rules! at { ($x:expr, $y:expr) => { h.event(egui::Event::PointerMoved(egui::pos2($x, $y))); h.run_steps(1); } }
                macro_rules! button { ($x:expr, $y:expr, $p:expr) => { h.event(egui::Event::PointerButton { pos: egui::pos2($x, $y), button: egui::PointerButton::Primary, pressed: $p, modifiers: Default::default() }); h.run_steps(1); } }
                at!(c.x, c.y); button!(c.x, c.y, true); at!(c.x - 60.0, c.y - 60.0); let to = if th { 150.0 } else { 105.0 }; at!(c.x - to, c.y - 120.0); button!(c.x - to, c.y - 120.0, false);
                h.query_by_label(tr("Draw")).unwrap().click(); h.run_steps(5);
                at!(c.x - 270.0, c.y - 75.0); button!(c.x - 270.0, c.y - 75.0, true);
                for i in 0..48 { at!(c.x - 270.0 + i as f32 * 5.0, c.y - 75.0 + (i as f32 * 0.6).sin() * 5.0); }
                button!(c.x - 30.0, c.y - 75.0, false);
                h.event(egui::Event::PointerGone);
                h.run_steps(30);
            }
            h.render().unwrap().save(dir.join(format!("{n}.png"))).unwrap();
            drop(h);
            u.webcam = None;
        }
    }
}
