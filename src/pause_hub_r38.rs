// Original Meritline full-screen pause-only page. No host artwork or new hooks.
// Dashboard sidebar and its renderer are deliberately not involved.
use super::*;
use super::pause_layout_r38 as layout;
#[path="update_labels_r45.rs"]
mod update_labels_r45;


const HEADING:&[u8]=include_bytes!("pause-heading.ttf");
const BODY:&[u8]=include_bytes!("pause-body.ttf");
const STRONG:&[u8]=include_bytes!("pause-strong.ttf");
const UI_REGULAR:&[u8]=include_bytes!("pause-text-regular.ttf");
const UI_SEMIBOLD:&[u8]=include_bytes!("pause-text-semibold.ttf");
const UI_ACTIONS:&[u8]=include_bytes!("pause-actions-bold.ttf");

// Scoped to this renderer; Classic keeps the original palette byte-for-byte.
thread_local! { static HUB_PANEL: std::cell::Cell<Option<crate::theme::Panel>> = const { std::cell::Cell::new(None) }; }
struct PanelScope(Option<crate::theme::Panel>);
impl Drop for PanelScope { fn drop(&mut self){ HUB_PANEL.with(|p|p.set(self.0)); } }
fn rgb(v:u32)->Color{
    let original=Color{r:(v>>16) as u8,g:(v>>8) as u8,b:v as u8,a:255};
    HUB_PANEL.with(|p| match p.get(){None=>original,Some(t)=>match v{
        0xF6EAF7|0xF8EFF8|0xFFF1FD|0xFFF9FD=>t.text,
        0xD1BBD4|0xE0CEE4|0xCFACC8=>t.muted,
        0xF4A3D0|0xF48DB7|0xE88AB1|0xEA95C9=>t.accent,
        0xF8F7F8|0xD9C8DF=>t.selection.from,
        0x28202B|0x352139=>t.selection_text,
        0x614867|0x725174=>t.selection_muted,
        0xF6EFF7=>t.tab_active,0x2D2031=>t.tab_active_text,0xF2E5F2=>t.tab_text,
        0xF6DBF8=>t.tab,0xF0D8F4=>t.tab_edge,
        0xEED5F4|0xFFE6FF|0xE0CADC=>t.divider,
        0xA18BA6|0x89788D=>t.track,0x4C3158|0x292333|0x20202B=>t.tab,
        0x88808C=>t.locked_icon,_=>original
    }})
}
fn alpha(v:u32,a:u8)->Color{Color{a,..rgb(v)}}

#[cfg(windows)]
#[link(name="gdi32")]
extern "system"{
    fn AddFontMemResourceEx(data:*mut std::ffi::c_void,size:u32,reserved:*mut std::ffi::c_void,count:*mut u32)->*mut std::ffi::c_void;
}
fn register_fonts(){
    static INIT:std::sync::Once=std::sync::Once::new();
    INIT.call_once(||{
        #[cfg(windows)] {
            // Private renamed OFL fonts; no system installation or font-name
            // changes to the conventional sidebar. GDI owns the private resources.
            let mut registered=0;
            for source in [HEADING,BODY,STRONG,UI_REGULAR,UI_SEMIBOLD,UI_ACTIONS]{
                let mut copy=source.to_vec();
                let mut count=0u32;
                let handle=unsafe{AddFontMemResourceEx(copy.as_mut_ptr().cast(),copy.len() as u32,std::ptr::null_mut(),&mut count)};
                if !handle.is_null()&&count>0{registered+=1;}
            }
            crate::runtime::log(&format!("PAUSE06 R38 PRIVATE FONTS {registered}/6"));
        }
    });
}
// R42B: use separately named, real static Open Sans 400/600 faces.
 // The 500 request in R42A resolved to 400; choose actual 600 for row labels.
fn body(strong:bool)->Font{
    Font{face:if strong{"Meritline Hub Semibold, Meritline Pause Geometric, Segoe UI Semibold, Arial".into()}else{"Meritline Hub Text, Meritline Pause Geometric, Segoe UI, Arial".into()},weight:if strong{600}else{400},scale:1.,uppercase:false}
}
fn medium()->Font{body(true)}
fn heading()->Font{Font{face:"Bahnschrift SemiBold Condensed, Meritline Pause Narrow, Arial Narrow, Arial".into(),weight:600,scale:1.,uppercase:true}}
// The footer alone requests bold button labels; other badges keep their old face.
fn footer_button_font()->Font{Font{face:"Arial, Segoe UI, Meritline Hub Semibold".into(),weight:700,scale:1.,uppercase:false}}
// Original high-contrast display font reserved for action captions.
fn actions()->Font{Font{face:"Meritline Hub Actions, Bahnschrift SemiBold Condensed, Arial Narrow, Arial".into(),weight:700,scale:1.,uppercase:true}}


// R42B: font metadata and glyph-coverage diagnostic only. Capture family names via the documented GDI API,
// once on the existing hub canvas. No game memory scans, font extraction,
// address guesses, new hooks, or changes to the sidebar.
#[cfg(windows)]
fn audit_fonts(c:&mut Canvas){
    use std::{collections::BTreeSet,ffi::c_void,sync::Once};
    #[repr(C)]
    struct LogFontW {
        height:i32,width:i32,escapement:i32,orientation:i32,weight:i32,
        italic:u8,underline:u8,strike_out:u8,charset:u8,
        out_precision:u8,clip_precision:u8,quality:u8,pitch_and_family:u8,
        face_name:[u16;32],
    }
    const _: [();92] = [();std::mem::size_of::<LogFontW>()];
    // Documented Win32 TEXTMETRICW ABI. Only the selected Meritline font
    // is queried; no font bitmap, outline, or asset data is copied.
    #[repr(C)]
    struct TextMetricW {
        height:i32,ascent:i32,descent:i32,internal_leading:i32,external_leading:i32,
        average_width:i32,max_width:i32,weight:i32,overhang:i32,aspect_x:i32,aspect_y:i32,
        first:u16,last:u16,default_char:u16,break_char:u16,
        italic:u8,underlined:u8,struck_out:u8,pitch_and_family:u8,charset:u8,
    }
    const _: [();60] = [();std::mem::size_of::<TextMetricW>()];
    type FontEnumProc=unsafe extern "system" fn(*const LogFontW,*const c_void,u32,isize)->i32;
    #[link(name="gdi32")]
    extern "system" {
        #[link_name="EnumFontFamiliesExW"]
        fn enumerate(dc:*mut c_void,filter:*mut LogFontW,callback:FontEnumProc,user:isize,flags:u32)->i32;
        #[link_name="GetTextFaceW"]
        fn selected_face(dc:*mut c_void,count:i32,name:*mut u16)->i32;
        #[link_name="GetTextMetricsW"]
        fn text_metrics(dc:*mut c_void,metrics:*mut TextMetricW)->i32;
        #[link_name="GetGlyphIndicesW"]
        fn glyph_indices(dc:*mut c_void,text:*const u16,count:i32,result:*mut u16,flags:u32)->u32;

    }
    unsafe extern "system" fn collect(font:*const LogFontW,_metric:*const c_void,_kind:u32,user:isize)->i32{
        if font.is_null()||user==0{return 0;}
        let names=unsafe{&mut *(user as *mut BTreeSet<String>)};
        let name=unsafe{&(*font).face_name};
        let end=name.iter().position(|&ch|ch==0).unwrap_or(name.len());
        let name=String::from_utf16_lossy(&name[..end]);
        // Log metadata only. Bound the inventory and ignore vertical aliases.
        if !name.is_empty()&&!name.starts_with('@')&&!name.chars().any(char::is_control){names.insert(name);}
        i32::from(names.len()<512)
    }
    static AUDIT:Once=Once::new();
    AUDIT.call_once(||{
        let dc=c.dc as *mut c_void;
        let mut families=BTreeSet::<String>::new();
        let mut filter:LogFontW=unsafe{std::mem::zeroed()};
        filter.charset=1; // DEFAULT_CHARSET, all character sets.
        let code=unsafe{enumerate(dc,&mut filter,collect,(&mut families as *mut BTreeSet<String>) as isize,0)};
        crate::runtime::log(&format!("PAUSE06 R44 FONT AUDIT BEGIN renderer=GDI families={} enum_result={} capped={}",families.len(),code,families.len()>=512));
        let mut line=Vec::new();
        for name in families{
            line.push(name);
            if line.len()==8{
                crate::runtime::log(&format!("PAUSE06 R44 FONT FAMILY {}",line.join(" | ")));
                line.clear();
            }
        }
        if !line.is_empty(){crate::runtime::log(&format!("PAUSE06 R44 FONT FAMILY {}",line.join(" | ")));}
        // Exercise the same selector used for actual hub text; the guard
        // restores the previous DC font and releases the temporary font.
        for (role,font,size) in [("heading",heading(),36.),("body",body(false),25.),("medium",medium(),25.),("strong",body(true),25.),("actions",actions(),layout::FOOTER_FONT_SIZE),("footer_button",footer_button_font(),16.)]{
            if let Some(_selected)=c.font("Conquistas",size,&font){
                let mut name=[0u16;128];
                let n=unsafe{selected_face(dc,name.len() as i32,name.as_mut_ptr())};
                let actual=if n>0{
                    String::from_utf16_lossy(&name[..(n as usize).min(name.len())]).trim_end_matches('\0').to_owned()
                }else{"<unavailable>".into()};
                crate::runtime::log(&format!("PAUSE06 R44 FONT SELECT role={} requested={} actual={} weight={}",role,font.face,actual,font.weight));
                let mut metrics:TextMetricW=unsafe{std::mem::zeroed()};
                if unsafe{text_metrics(dc,&mut metrics)}!=0 {
                    crate::runtime::log(&format!("PAUSE06 R44 FONT METRICS role={} requested_weight={} gdi_weight={} height={} ascent={} descent={} average_width={} overhang={}",role,font.weight,metrics.weight,metrics.height,metrics.ascent,metrics.descent,metrics.average_width,metrics.overhang));
                }else{
                    crate::runtime::log(&format!("PAUSE06 R44 FONT METRICS role={} unavailable",role));
                }
                // Query membership only; never log indices or extract glyph images.
                // Missing membership does not rule out GDI font linking at draw time.
                if role=="strong" {
                    for (name,sample) in [("xbox","LB RB A B"),("playstation","L1 R1 × ○"),("keyboard","← → Enter Esc")] {
                        let chars:Vec<u16>=sample.encode_utf16().collect();
                        let mut out=vec![0u16;chars.len()];
                        let result=unsafe{glyph_indices(dc,chars.as_ptr(),chars.len() as i32,out.as_mut_ptr(),1)};
                        if result==u32::MAX || result as usize!=chars.len(){
                            crate::runtime::log(&format!("PAUSE06 R44 GLYPH COVERAGE group={} unavailable",name));
                        }else{
                            let missing=out.iter().filter(|&&v|v==0xffff).count();
                            crate::runtime::log(&format!("PAUSE06 R44 GLYPH COVERAGE group={} supported={}/{} missing={}",name,chars.len()-missing,chars.len(),missing));
                        }
                    }
                }

            }else{
                crate::runtime::log(&format!("PAUSE06 R44 FONT SELECT role={} unavailable",role));
            }
        }
        crate::runtime::log("PAUSE06 R44 FONT AUDIT END native_text_api=unverified; nonenumerable fonts may be absent");
    });
}
#[cfg(not(windows))]
fn audit_fonts(_c:&mut Canvas){}

// Game-language labels (14 catalogs), not the desktop or frontend language.
// [achievements, trophies, all, unlocked, locked, pinned, empty, progress,
// time, pin, unpin, back, unlocked singular, locked singular, save error]
fn labels(ps:bool)->[&'static str;15]{
    use crate::locale::Locale::*;
    match crate::locale::active(){
        Pt|PtPt if ps=>["Conquistas","Troféus","Todos","Desbloqueados","Bloqueados","Fixados","Nenhum resultado","Progresso geral","Tempo jogado","Fixar","Desafixar","Voltar","Desbloqueado","Bloqueado","Não foi possível salvar os fixados"],
        Pt|PtPt=>["Conquistas","Troféus","Todas","Desbloqueadas","Bloqueadas","Fixadas","Nenhum resultado","Progresso geral","Tempo jogado","Fixar","Desafixar","Voltar","Desbloqueada","Bloqueada","Não foi possível salvar as fixadas"],
        Es=>["Logros","Trofeos","Todos","Desbloqueados","Bloqueados","Fijados","Sin resultados","Progreso general","Tiempo jugado","Fijar","Desfijar","Volver","Desbloqueado","Bloqueado","No se pudieron guardar los fijados"],
        Fr=>["Succès","Trophées","Tous","Déverrouillés","Verrouillés","Épinglés","Aucun résultat","Progression globale","Temps de jeu","Épingler","Désépingler","Retour","Déverrouillé","Verrouillé","Impossible d’enregistrer les épingles"],
        De=>["Erfolge","Trophäen","Alle","Freigeschaltet","Gesperrt","Angeheftet","Keine Ergebnisse","Gesamtfortschritt","Spielzeit","Anheften","Lösen","Zurück","Freigeschaltet","Gesperrt","Markierungen konnten nicht gespeichert werden"],
        It=>["Obiettivi","Trofei","Tutti","Sbloccati","Bloccati","Fissati","Nessun risultato","Progresso generale","Tempo di gioco","Fissa","Rimuovi","Indietro","Sbloccato","Bloccato","Impossibile salvare gli elementi fissati"],
        Pl=>["Osiągnięcia","Trofea","Wszystkie","Odblokowane","Zablokowane","Przypięte","Brak wyników","Ogólny postęp","Czas gry","Przypnij","Odepnij","Wstecz","Odblokowane","Zablokowane","Nie udało się zapisać przypiętych"],
        Ru=>["Достижения","Трофеи","Все","Открытые","Закрытые","Закреплённые","Нет результатов","Общий прогресс","Время в игре","Закрепить","Открепить","Назад","Открыто","Закрыто","Не удалось сохранить закреплённые"],
        Ko=>["도전 과제","트로피","전체","달성","미달성","고정","결과 없음","전체 진행도","플레이 시간","고정","고정 해제","뒤로","달성","미달성","고정 항목을 저장하지 못했습니다"],
        ZhCn=>["成就","奖杯","全部","已解锁","未解锁","已固定","无结果","总体进度","游戏时间","固定","取消固定","返回","已解锁","未解锁","无法保存固定项目"],
        ZhTw=>["成就","獎盃","全部","已解鎖","未解鎖","已釘選","沒有結果","整體進度","遊戲時間","釘選","取消釘選","返回","已解鎖","未解鎖","無法儲存釘選項目"],
        Ja=>["実績","トロフィー","すべて","解除済み","未解除","固定済み","結果なし","全体の進行度","プレイ時間","固定","固定解除","戻る","解除済み","未解除","固定項目を保存できませんでした"],
        Tr=>["Başarımlar","Kupalar","Tümü","Açılanlar","Kilitli","Sabitlenenler","Sonuç yok","Genel ilerleme","Oynama süresi","Sabitle","Sabitlemeyi kaldır","Geri","Açıldı","Kilitli","Sabitlenenler kaydedilemedi"],
        En|Unknown=>["Achievements","Trophies","All","Unlocked","Locked","Pinned","No results","Overall progress","Time played","Pin","Unpin","Back","Unlocked","Locked","Could not save pins"],
    }
}
// Community tab: [tab, title, welcome, instructions, open, failure,
// contribution item, credits item, acknowledgement, empty credits, section label].
fn community_labels()->[&'static str;11]{
    use crate::locale::Locale::*;
    match crate::locale::active(){
        Pt|PtPt=>["Sobre","Central Meritline","Escaneie o código QR com seu celular.","Ou acesse nossa comunidade pressionando","Abrir comunidade","Não foi possível abrir o navegador. Use o QR code.","Contribua com o Meritline","Créditos","Agradecemos a todos que contribuíram com testes, sugestões, relatos de problemas e apoio.","Os nomes dos colaboradores serão adicionados aqui.","Colaboradores"],
        Es=>["Acerca de","Centro Meritline","Escanea el código QR con tu móvil.","O accede a nuestra comunidad pulsando","Abrir comunidad","No se pudo abrir el navegador. Usa el código QR.","Contribuye a Meritline","Créditos","Gracias a quienes contribuyeron con pruebas, sugerencias, informes de errores y apoyo.","Aquí se añadirán los nombres de los colaboradores.","Colaboradores"],
        Fr=>["À propos","Espace Meritline","Scannez le code QR avec votre téléphone.","Ou rejoignez notre communauté en appuyant sur","Ouvrir la communauté","Impossible d’ouvrir le navigateur. Utilisez le code QR.","Contribuer à Meritline","Crédits","Merci à toutes les personnes qui ont contribué par leurs tests, suggestions, rapports de bugs et soutien.","Les noms des contributeurs seront ajoutés ici.","Contributeurs"],
        De=>["Über","Meritline-Zentrale","Scanne den QR-Code mit deinem Handy.","Oder öffne unsere Community mit","Community öffnen","Browser konnte nicht geöffnet werden. Nutze den QR-Code.","Meritline unterstützen","Mitwirkende","Danke an alle, die durch Tests, Vorschläge, Fehlerberichte und Unterstützung beigetragen haben.","Die Namen der Mitwirkenden werden hier ergänzt.","Mitwirkende"],
        It=>["Informazioni","Centro Meritline","Scansiona il codice QR con il telefono.","Oppure accedi alla community premendo","Apri community","Impossibile aprire il browser. Usa il codice QR.","Contribuisci a Meritline","Crediti","Grazie a chi ha contribuito con test, suggerimenti, segnalazioni e supporto.","I nomi dei collaboratori saranno aggiunti qui.","Collaboratori"],
        Pl=>["O programie","Centrum Meritline","Zeskanuj kod QR telefonem.","Lub dołącz do społeczności, naciskając","Otwórz społeczność","Nie można otworzyć przeglądarki. Użyj kodu QR.","Wspieraj Meritline","Podziękowania","Dziękujemy wszystkim za testy, sugestie, zgłoszenia błędów i wsparcie.","Nazwy współtwórców zostaną dodane tutaj.","Współtwórcy"],
        Ru=>["О программе","Центр Meritline","Отсканируйте QR-код телефоном.","Или откройте сообщество кнопкой","Открыть сообщество","Не удалось открыть браузер. Используйте QR-код.","Помочь Meritline","Благодарности","Спасибо всем, кто помогал тестировать, предлагал улучшения, сообщал об ошибках и поддерживал проект.","Имена участников будут добавлены здесь.","Участники"],
        Ko=>["정보","Meritline 센터","휴대전화로 QR 코드를 스캔하세요.","또는 커뮤니티 열기 버튼:","커뮤니티 열기","브라우저를 열 수 없습니다. QR 코드를 사용하세요.","Meritline에 기여하기","크레딧","테스트, 제안, 오류 제보 및 지원으로 기여해 주신 모든 분께 감사드립니다.","기여자 이름은 여기에 추가될 예정입니다.","기여자"],
        ZhCn=>["关于","Meritline 中心","使用手机扫描二维码。","或按下按钮加入社区：","打开社区","无法打开浏览器。请使用二维码。","为 Meritline 做贡献","鸣谢","感谢所有提供测试、建议、错误报告和支持的人。","贡献者的名字将在此添加。","贡献者"],
        ZhTw=>["關於","Meritline 中心","使用手機掃描 QR Code。","或按下按鈕加入社群：","開啟社群","無法開啟瀏覽器。請使用 QR Code。","為 Meritline 做出貢獻","誌謝","感謝所有提供測試、建議、錯誤回報與支持的人。","貢獻者的名字將在此新增。","貢獻者"],
        Ja=>["概要","Meritline センター","スマートフォンでQRコードを読み取ってください。","またはコミュニティを開くボタン：","コミュニティを開く","ブラウザーを開けません。QRコードをお使いください。","Meritline に貢献する","クレジット","テスト、提案、不具合報告、サポートにご協力いただいた皆様に感謝します。","貢献者の名前はここに追加されます。","貢献者"],
        Tr=>["Hakkında","Meritline merkezi","QR kodunu telefonunla tara.","Veya topluluğumuza katılmak için bas:","Topluluğu aç","Tarayıcı açılamadı. QR kodunu kullan.","Meritline’a katkıda bulun","Jenerik","Testler, öneriler, hata bildirimleri ve destekle katkıda bulunan herkese teşekkürler.","Katkıda bulunanların adları buraya eklenecek.","Katkıda bulunanlar"],
        En|Unknown=>["About","Meritline Hub","Scan the QR code with your phone.","Or join our community by pressing","Open community","Could not open the browser. Use the QR code.","Contribute to Meritline","Credits","Thank you to everyone who contributed through testing, suggestions, bug reports and support.","Contributor names will be added here.","Contributors"],
    }
}
fn pause_grade_name(i:usize)->&'static str{
    use crate::locale::Locale::*;
    let grades=match crate::locale::active(){
        Pt|PtPt=>["Platina","Ouro","Prata","Bronze"],Es=>["Platino","Oro","Plata","Bronce"],Fr=>["Platine","Or","Argent","Bronze"],De=>["Platin","Gold","Silber","Bronze"],
        It=>["Platino","Oro","Argento","Bronzo"],Pl=>["Platyna","Złoto","Srebro","Brąz"],Ru=>["Платина","Золото","Серебро","Бронза"],Ko=>["플래티넘","골드","실버","브론즈"],
        ZhCn=>["白金","金","银","铜"],ZhTw=>["白金","金","銀","銅"],Ja=>["プラチナ","ゴールド","シルバー","ブロンズ"],Tr=>["Platin","Altın","Gümüş","Bronz"],En|Unknown=>["Platinum","Gold","Silver","Bronze"],
    };grades[i.min(3)]
}
fn background(c:&mut Canvas){
    let background=super::packed_rgb::background();
    let(w,h)=(c.w as usize,c.h as usize);
    // RGB bytes are the exact flattened original wallpaper used in the mockup.
    // Avoid per-frame image decoding and keep the entire surface opaque.
    let px=c.px();
    if (w,h)==(1920,1080){
        for (out,src) in px.iter_mut().zip(background.chunks_exact(3)){
            *out=(u32::from(src[0])<<16)|(u32::from(src[1])<<8)|u32::from(src[2]);
        }
    }else{
        let cols:Vec<usize>=(0..w).map(|x|3*(x*1920/w)).collect();
        for (y,row) in px.chunks_exact_mut(w).enumerate(){
            let off=(y*1080/h)*1920*3;
            for (out,&x) in row.iter_mut().zip(&cols){
                let i=off+x;*out=(u32::from(background[i])<<16)|(u32::from(background[i+1])<<8)|u32::from(background[i+2]);
            }
        }
    }
    c.mask.fill(255);
}
fn label(a:&mut Paint,font:&Font,s:&str,x:f32,y:f32,w:f32,h:f32,size:f32,col:Color,flags:u32,stroke:bool){
    label_outline(a,font,s,x,y,w,h,size,col,flags,if stroke{1.1}else{0.});
}
fn label_outline(a:&mut Paint,font:&Font,s:&str,x:f32,y:f32,w:f32,h:f32,size:f32,col:Color,flags:u32,outline:f32){
    let g=a.g;
    let upper=if font.uppercase{s.to_uppercase()}else{s.to_owned()};
    let width=a.c.measure(&upper,size*g.s,font)/g.s;
    let size=(if width>w && width>0.{size*w/width}else{size}).max(12.);
    let (x,y,w,h)=(g.x+x*g.s,g.y+y*g.s,w*g.s,h*g.s);
    if outline>0.{
        let r=(outline*g.s).max(1.);
        for(dx,dy)in[(-r,0.),(r,0.),(0.,-r),(0.,r),(-r,-r),(r,-r),(-r,r),(r,r)]{
            a.c.text(s,x+dx,y+dy,w,h,size*g.s,font,rgb(0x201722),LINE|flags);
        }
    }
    a.c.text(s,x,y,w,h,size*g.s,font,col,LINE|flags);
}
// Render only footer captions on integer device coordinates with a symmetric
// radial outline. Keep the private display font and distinct Meritline colors.
fn footer_caption(a:&mut Paint,font:&Font,r:layout::FooterItem,caption:&str,size:f32){
    let g=a.g;
    let measured=a.c.measure(caption,size*g.s,font)/g.s;
    let fitted=if measured>r.text_width&&measured>0.{(size*r.text_width/measured).max(12.)}else{size};
    let x=(g.x+r.left*g.s).round();
    let y=(g.y+(layout::FOOTER_CENTER_Y+layout::FOOTER_OPTICAL_Y-layout::FOOTER_TEXT_H/2.)*g.s).round();
    let right=(g.x+(r.left+r.text_width)*g.s).round();
    let w=(right-x).max(1.);
    let h=(layout::FOOTER_TEXT_H*g.s).round().max(1.);
    for (dx,dy) in layout::footer_stroke_offsets(g.s){
        a.c.text(caption,x+dx,y+dy,w,h,fitted*g.s,font,rgb(0x211923),LINE|DT_RIGHT);
    }
    a.c.text(caption,x,y,w,h,fitted*g.s,font,rgb(0xFFF9FD),LINE|DT_RIGHT);
}
// Measure once using the same GDI face and scale as the displayed captions.
fn footer(a:&mut Paint,hub:&Hub,primary:Option<&str>,back_label:&str,select:&str,back:&str,controller:bool){
    let font=actions();
    let scale=a.g.s;
    let size=layout::FOOTER_FONT_SIZE;
    let primary_width=primary.map(|s|a.c.measure(s,size*scale,&font)/scale);
    let back_width=a.c.measure(back_label,size*scale,&font)/scale;
    let geometry=layout::footer_layout(primary_width,back_width,controller);
    let badge_font=footer_button_font();
    let mut draw_item=|r:layout::FooterItem,caption:&str,key:&str|{
        footer_caption(a,&font,r,caption,size);
        badge(a,&badge_font,r.badge_x,layout::FOOTER_CENTER_Y-layout::FOOTER_BADGE_H/2.,r.badge_width,layout::FOOTER_BADGE_H,key,controller);
    };
    if let (Some(r),Some(caption))=(geometry.primary,primary){draw_item(r,caption,select);}
    draw_item(geometry.back,back_label,back);
    // Clicks use the geometry of the last successfully drawn pause footer.
    if hub.pause_footer.replace(Some(geometry))!=Some(geometry){
        #[cfg(windows)]
        crate::runtime::log(&format!("PAUSE06 R44 FOOTER layout={:?} center_y={} gap={} controller={} optical_y={} size={} stroke={}",geometry,layout::FOOTER_CENTER_Y,layout::FOOTER_ACTION_GAP,controller,layout::FOOTER_OPTICAL_Y,layout::FOOTER_FONT_SIZE,layout::FOOTER_STROKE));
        #[cfg(not(windows))]
        crate::linux_runtime::log(&format!("PAUSE06 R44 FOOTER layout={:?} center_y={} gap={} controller={} optical_y={} size={} stroke={}",geometry,layout::FOOTER_CENTER_Y,layout::FOOTER_ACTION_GAP,controller,layout::FOOTER_OPTICAL_Y,layout::FOOTER_FONT_SIZE,layout::FOOTER_STROKE));
    }
}
fn tab(a:&mut Paint,x:f32,w:f32,selected:bool){
    let g=a.g;let y=layout::TAB_Y;let h=layout::TAB_H;
    let (px,py,pw,ph)=(g.x+x*g.s,g.y+y*g.s,w*g.s,h*g.s);
    let tilt=layout::TAB_LEAN*g.s;
    let coverage=|xx:f32,yy:f32|{
        let s=((yy-py)/ph).clamp(0.,1.);
        (xx-(px+tilt*(1.-s))).min(px+pw-tilt*s-xx).min(yy-py).min(py+ph-yy)+0.5
    };
    a.c.paint(px,py,px+pw,py+ph,|_,_|if selected{rgb(0xF6EFF7)}else{alpha(0xF6DBF8,15)},coverage);
    if !selected{
        a.c.paint(px,py,px+pw,py+ph,|_,_|alpha(0xF0D8F4,65),|xx,yy|{let v=coverage(xx,yy);v.min(1.5-v)});
    }
}
fn badge(a:&mut Paint,font:&Font,x:f32,y:f32,w:f32,h:f32,s:&str,round:bool){
    let g=a.g;
    let left=g.x+x*g.s;let top=g.y+y*g.s;
    if round{
        a.c.circle(left+w*g.s/2.,top+h*g.s/2.,h*g.s/2.,rgb(0x211923));
        a.c.circle(left+w*g.s/2.,top+h*g.s/2.-0.05*g.s,(h/2.-1.65)*g.s,rgb(0xF9F7FA));
    }else{
        a.rect(x,y,w,h,5.,rgb(0x211923));a.rect(x+1.5,y+1.5,w-3.,h-3.,3.7,rgb(0xF9F7FA));
    }
    // Generic original geometric marks for PlayStation-style prompts.
    // No dependency on missing character glyphs or game icon textures.
    if round && (s=="×" || s=="○"){
        let cx=left+w*g.s/2.;let cy=top+h*g.s/2.;
        let ink=rgb(0x211923);
        if s=="○"{
            a.c.ring(cx,cy,6.4*g.s,2.0*g.s,ink);
        }else{
            let half=5.5*g.s;let stroke=1.25*g.s;
            a.c.paint(cx-half-2.,cy-half-2.,cx+half+2.,cy+half+2.,|_,_|ink,|px,py|{
                let dx=(px-cx).abs();let dy=(py-cy).abs();
                (stroke+0.5-(dx-dy).abs()*0.70710678).min(half+0.5-dx.max(dy))
            });
        }
        return;
    }
    if !round && (s=="←" || s=="→"){
        let cx=left+w*g.s/2.;let cy=top+h*g.s/2.;
        let direction=if s=="→"{1.}else{-1.};
        let half=7.*g.s;let arm=4.8*g.s;let thick=1.1*g.s;
        let ink=rgb(0x211923);
        a.c.paint(cx-half-2.,cy-arm-2.,cx+half+2.,cy+arm+2.,|_,_|ink,|px,py|{
            let dx=(px-cx)*direction;let dy=(py-cy).abs();
            let shaft=(thick+0.5-dy).min(half+0.5-dx.abs());
            let arrow=(thick+0.5-((half-dx)-dy).abs()*0.70710678).min(arm+0.5-dy).min(dx-half+arm+0.5);
            shaft.max(arrow)
        });
        return;
    }
    label(a,font,s,x+2.,y,w-4.,h,if s.chars().count()>2{12.}else{16.},rgb(0x211923),DT_CENTER,false);
}
// Integer module scaling keeps the QR quiet zone and scan edges sharp.
fn community_qr(a:&mut Paint){
    let qr=super::packed_rgb::qr();
    let g=a.g;
    let side=(140.*g.s).round().max(41.) as usize;
    let x=(g.x+layout::QR_CX*g.s-side as f32/2.).round();
    let y=(g.y+layout::QR_CY*g.s-side as f32/2.).round();
    let length=side as f32;
    a.c.paint(x,y,x+length,y+length,|xx,yy|{
        let sx=(((xx-x)*layout::QR_SIDE as f32/length) as usize).min(layout::QR_SIDE-1);
        let sy=(((yy-y)*layout::QR_SIDE as f32/length) as usize).min(layout::QR_SIDE-1);
        let i=(sy*layout::QR_SIDE+sx)*3;
        Color{r:qr[i],g:qr[i+1],b:qr[i+2],a:255}
    },|_,_|1.);
}
fn wrapped(a:&mut Paint,font:&Font,text:&str,x:f32,y:f32,w:f32,h:f32,size:f32,color:Color){
    let g=a.g;
    a.c.text(text,g.x+x*g.s,g.y+y*g.s,w*g.s,h*g.s,size*g.s,font,color,0x10|DT_END_ELLIPSIS);
}
fn support_page(a:&mut Paint,hub:&Hub,controller:bool,select:&str,back:&str,back_label:&str){
    let l=community_labels();let u=update_labels_r45::labels();let title_font=heading();let strong_font=body(true);let regular=body(false);
    let fg=rgb(0xF6EAF7);let accent=rgb(0xF4A3D0);let muted=rgb(0xD1BBD4);
    label(a,&title_font,l[1],47.,166.,759.,44.,29.,fg,0,false);
    for (i,text) in [l[6],l[7],u[0]].into_iter().enumerate(){
        let y=layout::COMMUNITY_ROW_Y+i as f32*layout::COMMUNITY_ROW_STEP;
        let active=hub.community_selected==i;
        list_row(a,y,layout::ROW_W,layout::ROW_H,active);
        label(a,&regular,text,64.,y,715.,layout::ROW_H,27.,if active{rgb(ROW_INK)}else{fg},0,false);
    }
    list_counter(a,hub.community_selected+1,layout::COMMUNITY_ROWS,919.);

    let page_title=[l[6],l[7],u[0]][hub.community_selected.min(2)];
    label(a,&title_font,page_title,908.,166.,966.,48.,32.,fg,0,false);
    a.rect(908.,221.,76.,3.,1.5,accent);
    if hub.community_selected==0{
        // Small QR card on the detail side; the original wallpaper remains visible.

        // R45C: measure both localized lines at the same font size.
        // Keep the action glyph attached to the second line in every locale.
        let x=layout::COMMUNITY_LINK_X; let max_w=layout::COMMUNITY_LINK_W; let bw=if controller{28.}else{66.};
        let gap=8.; let mut size=24.;
        let scale=a.g.s;
        while size>12. {
            let first=a.c.measure(l[2],size*scale,&regular)/scale;
            let second=a.c.measure(l[3],size*scale,&regular)/scale;
            if first<=max_w-4. && second+bw+gap<=max_w-4.{break;}
            size-=0.5;
        }
        a.rect(908.,278.,898.,189.,0.,rgb(0x20202B));
        community_qr(a);
        let line_h=36.;
        let center=layout::QR_CY;
        let top=center-line_h;
        label(a,&regular,l[2],x,top,max_w,line_h,size,fg,0,false);
        let width=(a.c.measure(l[3],size*scale,&regular)/scale).min(max_w-bw-gap-4.);
        label(a,&regular,l[3],x,top+line_h,width+3.,line_h,size,fg,0,false);
        badge(a,&footer_button_font(),x+width+gap,top+line_h+(line_h-28.)/2.,bw,28.,select,controller);
        if hub.support_error{wrapped(a,&regular,l[5],x,477.,max_w,63.,17.,accent);}
    }else if hub.community_selected==1{
        wrapped(a,&regular,l[8],908.,255.,966.,115.,24.,fg);
        let names=layout::credits();
        if names.is_empty(){
            label(a,&regular,l[9],908.,393.,966.,58.,22.,muted,0,false);
        }else{
            label(a,&title_font,l[10],908.,364.,966.,46.,27.,fg,0,false);
            let page=hub.credit_page.min(layout::credit_pages()-1);
            for (i,name) in names.iter().skip(page*layout::CREDIT_PAGE_SIZE).take(layout::CREDIT_PAGE_SIZE).enumerate(){
                let x=908.+(i%2) as f32*490.;
                let y=421.+(i/2) as f32*57.;
                // User-approved names only. Keep long names within their columns.
                label(a,&regular,name,x,y,456.,53.,23.,fg,0,false);
            }
            if layout::credit_pages()>1{
                let selection=format!("{} / {}",page+1,layout::credit_pages());
                label(a,&regular,"‹",908.,880.,52.,45.,30.,if page>0{fg}else{muted},DT_CENTER,false);
                label(a,&regular,&selection,963.,880.,134.,45.,22.,fg,DT_CENTER,false);
                label(a,&regular,"›",1100.,880.,52.,45.,30.,if page+1<layout::credit_pages(){fg}else{muted},DT_CENTER,false);
            }
        }
    }else{
        use super::updater_r45::{self,State};
        label(a,&regular,&format!("{}: v{}",u[1],updater_r45::VERSION),908.,255.,966.,58.,25.,fg,0,false);
        let revision=updater_r45::revision();
        let state=updater_r45::state();
        if matches!(&state,State::Available(..)){hub.pause_update_seen.set(Some(revision));}
        let (message,detail)=match state{
            State::Idle=>(u[2].to_string(),None),
            State::Checking=>(u[3].to_string(),None),
            State::Current=>(u[4].to_string(),None),
            State::Available(v,_,_)=>(format!("{} v{}",u[5],v),Some(u[6])),
            State::Downloading=>(u[7].to_string(),None),
            State::Restart(v)=>(format!("v{v}"),Some(u[8])),
            State::Error=>(u[9].to_string(),None),
        };
        wrapped(a,&regular,&message,908.,342.,930.,115.,26.,accent);
        if let Some(detail)=detail{wrapped(a,&regular,detail,908.,475.,930.,140.,24.,fg);}
    }
    let primary=match hub.community_selected{
        0=>Some(l[4]),
        2=>match super::updater_r45::state(){
            super::updater_r45::State::Available(..)=>Some(u[10]),
            super::updater_r45::State::Checking|super::updater_r45::State::Downloading|super::updater_r45::State::Restart(_)=>None,
            _=>Some(u[0]),
        },
        _=>None,
    };
    footer(a,hub,primary,back_label,select,back,controller);
}
// Preview 1: read-only live preferences; no registry writes or runtime actions.
// One continuous pixel-composited gradient, without overlapping strips.
fn fade_rect(a:&mut Paint,x:f32,y:f32,w:f32,h:f32,color:u32,first:u8,last:u8,hold:f32){
    let g=a.g;let left=g.x+x*g.s;let top=g.y+y*g.s;let width=w*g.s;let height=h*g.s;
    a.c.paint(left,top,left+width,top+height,|px,_|{
        let t=(((px-left)/width-hold)/(1.-hold)).clamp(0.,1.);
        alpha(color,(first as f32+(last as f32-first as f32)*t).round() as u8)
    },|_,_|1.);
}
// Native geometric selector chevron, antialiased in device pixels.
fn selector_chevron(a:&mut Paint,x:f32,y:f32,right:bool,ink:Color){
    let g=a.g;let cx=g.x+x*g.sx;let cy=g.y+y*g.s;
    let direction=if right{1.}else{-1.};
    let half=4.5*g.s;let arm=9.*g.s;let radius=1.45*g.s;
    a.c.paint(cx-half-radius-1.,cy-arm-radius-1.,cx+half+radius+1.,cy+arm+radius+1.,|_,_|ink,|px,py|{
        let dx=(px-cx)*direction;let dy=(py-cy).abs();
        let vx=-2.*half;let vy=arm;
        let t=(((dx-half)*vx+dy*vy)/(vx*vx+vy*vy)).clamp(0.,1.);
        let ex=dx-half-t*vx;let ey=dy-t*vy;
        (radius+0.5-(ex*ex+ey*ey).sqrt()).clamp(0.,1.)
    });
}
// The highlighted row and the line under each row, the same on every pause tab.
const ROW_INK:u32=0x28202B;
fn list_row(a:&mut Paint,y:f32,w:f32,h:f32,active:bool){
    if active{fade_rect(a,layout::ROW_X,y,w,h,0xF8F7F8,255,76,0.48);}
    a.rect(layout::ROW_X,y+h,w,1.,0.,alpha(0xEED5F4,38));
}
fn list_counter(a:&mut Paint,index:usize,count:usize,y:f32){
    label(a,&body(false),&format!("{index} / {count}"),layout::ROW_X,y,300.,45.,23.,rgb(0xF6EAF7),0,false);
}
fn settings_preview(a:&mut Paint,hub:&Hub,p:&crate::settings::Preferences,controller:bool,select:&str,back:&str,back_label:&str,theme:&Theme,theme_pos:(usize,usize)){
    use crate::settings as cfg;
    let tr=crate::locale::interface;
    let fg=rgb(0xF6EAF7);let muted=rgb(0xD1BBD4);let regular=body(false);
    let on=|v:bool| if v{tr("On")}else{tr("Off")};
    let mut rows:Vec<(&str,String)>=Vec::new();
    for group in 0..3 { rows.extend(match group{
        0=>vec![(tr("Open / close overlay"),cfg::controller_name(p.controller)),(tr("Keyboard"),cfg::shortcut_name(p.shortcut)),(crate::locale::interface("Previous tab"),cfg::controller_name(p.achievements_pad)),(tr("Keyboard"),cfg::shortcut_name(p.achievements_key)),(crate::locale::interface("Next tab"),cfg::controller_name(p.settings_pad)),(tr("Keyboard"),cfg::shortcut_name(p.settings_key)),(tr("Controller icons"),p.prompt_label().into())],
        1=>vec![(tr("Unlock notifications"),on(p.notifications).into()),(tr("Notification sound"),on(p.sound).into()),(tr("Volume"),format!("{}%",p.volume_pct())),(tr("Notification position"),p.position_label().into()),(tr("Notification duration"),format!("{} s",p.notification_seconds())),(crate::locale::interface("Notification style"),p.notification_label().into()),(crate::locale::interface("Test variant"),p.preview_label().into()),(tr("Test notification"),String::new())],
        _=>vec![(crate::locale::interface("Interface style"),p.interface_label().into()),(tr("Theme"),crate::locale::theme_name(&theme.name).to_owned()),(tr("Open themes folder"),String::new()),(tr("Navigation sound"),on(p.nav_sound).into())],
    }); }
    let descriptions=[
        ("Choose the controller button used to open and close the Meritline overlay.","Defina o botão do controle utilizado para abrir e fechar o painel da Meritline."),
        ("Choose the keyboard shortcut for the overlay.","Escolha o atalho do teclado para abrir o painel."),
        ("Move to the previous tab with this button.","Volte à aba anterior com este botão."),
        ("Keyboard shortcut for the previous tab.","Atalho de teclado para a aba anterior."),
        ("Move to the next tab with this button.","Avance para a próxima aba com este botão."),
        ("Keyboard shortcut for the next tab.","Atalho de teclado para a próxima aba."),
        ("Choose the controller prompt style.","Escolha o estilo dos ícones do controle."),
        ("Show achievement unlock notifications.","Exiba notificações ao desbloquear conquistas."),
        ("Play notification sounds.","Reproduza sons das notificações."),
        ("Adjust notification sound volume.","Ajuste o volume das notificações."),
        ("Choose where notifications appear.","Escolha onde as notificações aparecem."),
        ("Choose how long notifications remain visible.","Escolha por quanto tempo as notificações ficam visíveis."),
        ("Choose the visual notification style.","Escolha o estilo visual das notificações."),
        ("Choose the notification test variant.","Escolha o tipo de notificação de teste."),
        ("Preview a notification.","Visualize uma notificação de teste."),
        ("Choose the interface style.","Escolha o estilo da interface."),
        ("Choose the appearance of Meritline.","Escolha a aparência da Meritline."),
        ("Open the folder containing themes.","Abra a pasta que contém os temas."),
        ("Play a sound when moving in the Hub.","Reproduza um som ao navegar no Hub."),
];
    if let Some(value)=&hub.remap_text { if hub.settings_selected<6 { rows[hub.settings_selected].1=value.clone(); } }
    let start=hub.settings_start;
    for i in start..rows.len(){
        let y=layout::settings_y(start,i);let group=layout::settings_group(i);
        if y-42.>=layout::SETTINGS_BOTTOM{break;}
        if (i==start||layout::settings_group(i-1)!=group)&&y<=layout::SETTINGS_BOTTOM{
            label(a,&heading(),cfg::title(group+1),47.,y-42.,953.,40.,29.,fg,0,false);
        }
        if y+72.>layout::SETTINGS_BOTTOM{break;}
        let active=hub.settings_selected==i;
        list_row(a,y,953.,72.,active);
        let ink=if active{rgb(ROW_INK)}else{fg};
        label(a,&regular,rows[i].0,64.,y,490.,72.,27.,ink,0,false);
        if i==9{
            let fraction=p.volume as f32/4.;
            let x=650.;let w=185.;let mid=y+36.;let t=fraction.clamp(0.,1.);
            a.rect(x,mid-6.,w,12.,0.,rgb(0x302638));a.rect(x+1.5,mid-4.5,w-3.,9.,0.,rgb(0xA18BA6));
            a.rect(x+1.5,mid-4.5,(w-3.)*t,9.,0.,rgb(0xF48DB7));
            a.rect(x+w*t-2.5,mid-10.,5.,20.,0.,rgb(0x302638));a.rect(x+w*t-1.,mid-8.,2.,16.,0.,rgb(0xF48DB7));
            label(a,&regular,&rows[i].1,850.,y,125.,72.,26.,ink,DT_RIGHT,false);
        }else if matches!(i,7|8|18){
            let enabled=match i{7=>p.notifications,8=>p.sound,_=>p.nav_sound};
            label(a,&regular,&rows[i].1,730.,y,150.,72.,26.,ink,DT_RIGHT,false);
            let track=if enabled{rgb(0xE88AB1)}else{rgb(0x89788D)};
            let linear=|v:u8|{let x=v as f32/255.;if x<=0.04045{x/12.92}else{((x+0.055)/1.055).powf(2.4)}};
            let lum=0.2126*linear(track.r)+0.7152*linear(track.g)+0.0722*linear(track.b);
            let knob=if lum>0.179{Color{r:24,g:24,b:28,a:255}}else{Color{r:255,g:255,b:255,a:255}};
            a.rect(902.,y+23.,58.,26.,13.,rgb(0x302638));a.rect(903.,y+24.,56.,24.,12.,track);
            a.rect(if enabled{936.}else{906.},y+26.,20.,20.,10.,knob);
        }else if let Some((index,total))=match i{6=>Some((p.prompt_mode,3)),10=>Some((p.corner,7)),11=>Some((p.duration,6)),12 if !cfg!(all(windows,feature="community-build"))=>Some((p.notification_style,5)),13 if !cfg!(all(windows,feature="community-build"))=>Some((p.preview_kind,match p.effective_notification(){2=>3,3|4=>4,_=>1})),15=>Some((p.interface_style,4)),16=>Some(theme_pos),_=>None}{
            label(a,&regular,&rows[i].1,550.,y,250.,72.,25.,ink,DT_RIGHT,false);
            let current=index.min(total.saturating_sub(1))+1;
            label(a,&regular,&current.to_string(),806.,y,34.,72.,25.,ink,DT_CENTER,false);
            label(a,&regular,"/",844.,y,22.,72.,25.,Color{a:115,..ink},DT_CENTER,false);
            label(a,&regular,&total.to_string(),870.,y,38.,72.,25.,ink,DT_CENTER,false);
            selector_chevron(a,940.,y+36.,false,ink);
            selector_chevron(a,978.,y+36.,true,ink);
        }else{label(a,&regular,&rows[i].1,550.,y,425.,72.,25.,ink,DT_RIGHT,false);}
    }
    a.rect(1010.,221.,6.,600.,3.,alpha(0xEED5F4,45));
    let last=layout::settings_scroll(0,layout::SETTINGS_ROWS-1).max(1);
    a.rect(1010.,221.+(600.-228.)*start as f32/last as f32,6.,228.,3.,alpha(0xEED5F4,125));
    let i=hub.settings_selected.min(rows.len()-1);
    label(a,&heading(),rows[i].0,1170.,179.,696.,48.,32.,fg,0,false);
    fade_rect(a,1170.,231.,696.,2.,0xF4A3D0,255,0,0.);
    let mut description=crate::locale::interface(descriptions[i].0).to_owned();
    if i<2 {description.push(' ');description.push_str(tr("Left or right turns it off or on."));}
    wrapped(a,&regular,&description,1170.,253.,696.,190.,27.,fg);
    list_counter(a,i+1,rows.len(),895.);

    if hub.remap_text.is_some(){footer(a,hub,None,crate::locale::interface("Cancel"),select,back,controller);}else{footer(a,hub,if hub.settings_selected<6{Some(crate::locale::interface("Change"))}else{None},back_label,select,back,controller);}
}

// Reuse the flattened Classic wallpaper as a tone-on-tone detail map.
// Its original diagonal gradient is reconstructed analytically; only the
// residual artwork detail is transferred to the selected theme background.
// That is work for every pixel of the page, so the finished picture is kept
// until the size or the theme's background changes.
thread_local! { static THEMED: std::cell::RefCell<Option<(i32,i32,crate::theme::Fill,Vec<u32>)>> = const { std::cell::RefCell::new(None) }; }
fn themed_background(c:&mut Canvas,theme:&Theme){
    let (w,h,fill)=(c.w,c.h,theme.panel.background);
    THEMED.with_borrow_mut(|kept|match kept{
        Some((kw,kh,kf,px)) if (*kw,*kh,*kf)==(w,h,fill)=>{c.px().copy_from_slice(px);c.mask.fill(255);}
        _=>{paint_themed_background(c,theme);*kept=Some((w,h,fill,c.px().to_vec()));}
    });
}
fn paint_themed_background(c:&mut Canvas,theme:&Theme){
    let background=super::packed_rgb::background();
    let (w,h)=(c.w as f32,c.h as f32);
    let sample=theme.panel.background.sampler(0.,0.,w,h);
    c.mask.fill(255);
    c.paint(0.,0.,w,h,|x,y|{
        let sx=((x/w)*1920.) as usize;
        let sy=((y/h)*1080.) as usize;
        let sx=sx.min(1919);let sy=sy.min(1079);
        let i=(sy*1920+sx)*3;
        let reference=(99.95+0.0332075*sx as f32-0.0515225*sy as f32).clamp(67.,144.);
        let detail=((background[i] as f32-reference)/reference).clamp(-0.65,0.35);
        let base=sample(x,y);
        let tone=|b:u8| (b as f32*(1.+detail)).clamp(0.,255.) as u8;
        Color{r:tone(base.r),g:tone(base.g),b:tone(base.b),a:255}
    },|_,_|1.);
}

pub(super) fn render(hub:&Hub,p:&Progress,icons:&[Option<Icon>],ps:bool,g:Geometry,controller:bool,prefs:&crate::settings::Preferences,theme:&Theme,custom:bool,theme_pos:(usize,usize))->Option<Canvas>{
    if g.s<0.3{return None;}
    register_fonts();
    let mut c=Canvas::new(g.w,g.h)?;
    audit_fonts(&mut c);
    let _scope=PanelScope(HUB_PANEL.with(|p|p.replace(if custom{Some(theme.panel)}else{None})));
    if custom {themed_background(&mut c,theme);} else {background(&mut c);}
    let fg=rgb(0xF6EAF7);let muted=rgb(0xD1BBD4);let accent=rgb(0xF4A3D0);
    let pal=Palette{panel:rgb(0x4C3158),line:alpha(0xEED5F4,43),muted,text:fg,accent,accent_text:accent,locked:rgb(0x88808C),track:alpha(0xEED5F4,43),icon_radius:4.};
    let mut a=Paint{c,g,p:pal,body:body(false),strong:body(true)};
    let title_font=heading();let strong_font=body(true);let regular=body(false);
    let l=labels(ps);let ps_pad=ps;
    let (prev,next,select,back)=if controller{if ps_pad{("L1","R1","×","○")}else{("LB","RB","A","B")}}else{("←","→","Enter","Esc")};
    // Report the current UI hint family once per mode, not device identity.
    // The existing badges remain exactly the same; no host icon lookups.
    {
        use std::sync::atomic::{AtomicU8,Ordering};
        static SEEN:AtomicU8=AtomicU8::new(0);
        let (bit,mode)=if !controller{(1,"keyboard")}else if ps_pad{(2,"playstation_theme")}else{(4,"xbox_theme")};
        if SEEN.fetch_or(bit,Ordering::Relaxed)&bit==0{
            #[cfg(windows)]
            crate::runtime::log(&format!("PAUSE06 R44 PROMPTS mode={} provider=meritline_primitives ps_symbols=geometry keyboard_arrows=geometry prev={} next={} select={} back={} host_ui_api=unverified",mode,prev,next,select,back));
            #[cfg(not(windows))]
            crate::linux_runtime::log(&format!("PAUSE06 R44 PROMPTS mode={} provider=meritline_primitives ps_symbols=geometry keyboard_arrows=geometry prev={} next={} select={} back={} host_ui_api=unverified",mode,prev,next,select,back));
        }
    }

    let banner_version=match super::updater_r45::state(){super::updater_r45::State::Available(v,_,_)=>Some(v),_ if layout::UPDATE_BANNER_DEMO=>Some("1.6.0".to_string()),_=>None};
    if let Some(v)=banner_version{
        let y=-a.g.y/a.g.s;
        let x=-a.g.x/a.g.s;
        let w=a.g.w as f32/a.g.s;
        a.rect(x,y,w,layout::UPDATE_BANNER_H,0.,rgb(0x292333));
        let u=update_labels_r45::labels();
        label(&mut a,&regular,&format!("{}Meritline — {} v{}  ›",if layout::UPDATE_BANNER_DEMO&&!matches!(super::updater_r45::state(),super::updater_r45::State::Available(..)){"[DEMO] "}else{""},u[5],v),0.,y,1920.,layout::UPDATE_BANNER_H,17.,fg,DT_CENTER,false);
    }
    let title=if ps{l[1]}else{l[0]};
    label(&mut a,&title_font,title,46.,25.,1000.,54.,36.,rgb(0xF8EFF8),0,false);
    badge(&mut a,&strong_font,47.,105.,31.,23.,prev,false);
    for (i,&(x,w)) in layout::TABS.iter().enumerate(){
        let active=hub.pause_tab_index()==Some(i);
        let tab_label=if i==layout::SETTINGS_TAB{crate::settings::title(0)}else if i==layout::SUPPORT_TAB{community_labels()[0]}else{l[2+i]};
        tab(&mut a,x,w,active);
        label(&mut a,&title_font,tab_label,x+11.,layout::TAB_Y,w-22.,layout::TAB_H,layout::TAB_TEXT,if active{rgb(0x2D2031)}else{rgb(0xF2E5F2)},DT_CENTER,false);
    }
    badge(&mut a,&strong_font,layout::TAB_NEXT_X,105.,31.,23.,next,false);
    if hub.settings_open{
        settings_preview(&mut a,hub,prefs,controller,select,back,l[11],theme,theme_pos);
        a.c.finish();return Some(a.c);
    }
    if hub.support_open{
        support_page(&mut a,hub,controller,select,back,l[11]);
        a.c.finish();return Some(a.c);
    }
    let (n,score)=p.unlocked();
    let count=LIST.len()+usize::from(ps);
    let earned=n+usize::from(ps&&n==LIST.len());
    let items=hub.items(p,ps);
    let pos=layout::position(items.len(),hub.page,hub.selected);
    let (page,sel)=layout::split(items.len(),pos);
    label(&mut a,&title_font,&format!("{} {}",items.len(),title.to_lowercase()),47.,170.,440.,40.,29.,fg,0,false);
    a.text(&format!("{earned} {}",l[3].to_lowercase()),500.,173.,306.,34.,20.,muted,false,DT_RIGHT);
    // No search, sort, web-style divider or hidden form in this page.
    if items.is_empty(){a.text(l[6],47.,221.,759.,78.,25.,muted,false,0);}
    for (slot,&id) in items.iter().skip(page*layout::ROWS).take(layout::ROWS).enumerate(){
        let y=layout::ROW_Y+slot as f32*layout::STEP;
        let unlocked=done(p,id);let selected=slot==sel;let (name,pts,_)=details(id);
        list_row(&mut a,y,layout::ROW_W,layout::ROW_H,selected);
        let row_fg=if selected{rgb(ROW_INK)}else{fg};
        let row_muted=if selected{rgb(ROW_INK)}else{muted};
        a.art(icons,id,59.,y+13.,52.,unlocked);
        label(&mut a,&regular,&name,126.,y,527.,78.,27.,row_fg,0,false);
        if hub.pins.contains(&id){a.glyph(PIN,660.,y+28.,22.,row_muted,0);}
        a.glyph(if unlocked{CHECK}else{LOCK},705.,y+29.,20.,if selected{rgb(ROW_INK)}else if unlocked{accent}else{muted},0);
        if ps{
            let tier=grade(id);
            let cup=if selected{rgb([0x1F3560,0x4E3B08,0x2B3444,0x5A2C12][tier])}else{tier_color(tier)};
            a.glyph(TROPHY,768.,y+28.,22.,cup,if unlocked{255}else{0});
        }else{a.text(&format!("{pts} G"),729.,y,60.,78.,22.,row_muted,false,DT_RIGHT);}
    }
    if items.len()>layout::ROWS{
        a.rect(816.,221.,6.,670.,3.,alpha(0xEED5F4,45));
        let thumb=(670.*layout::ROWS as f32/items.len() as f32).max(36.);
        let pages=items.len().div_ceil(layout::ROWS).max(1);
        let offset=(670.-thumb)*page as f32/(pages-1).max(1) as f32;
        a.rect(816.,221.+offset,6.,thumb,3.,alpha(0xEED5F4,125));
    }
    let index=if items.is_empty(){0}else{pos+1};
    list_counter(&mut a,index,items.len(),919.);
    let selected=items.get(pos).copied();
    if let Some(id)=selected{
        let unlocked=done(p,id);let(name,pts,desc)=details(id);
        a.rect(1254.,224.,260.,260.,9.,alpha(0x04000E,75));
        a.art(icons,id,1266.,230.,236.,unlocked);
        a.c.outline(g.x+1266.*g.s,g.y+230.*g.s,236.*g.s,236.*g.s,g.s.max(1.),rgb(0xE0CADC));
        label(&mut a,&title_font,&name,909.,486.,950.,60.,36.,rgb(0xFFF1FD),DT_CENTER,false);
        // Word-wrap, to the two-line area in the approved layout.
        a.c.text(&desc,g.x+915.*g.s,g.y+548.*g.s,938.*g.s,62.*g.s,23.*g.s,&regular,rgb(0xE0CEE4),DT_CENTER|0x10|DT_END_ELLIPSIS);
        let status=if unlocked{l[12]}else{l[13]};
        let award=if ps{pause_grade_name(grade(id)).to_owned()}else{format!("{pts} G")};
        let sw=(a.c.measure(status,21.*g.s,&regular)/g.s).clamp(65.,480.);
        let aw=(a.c.measure(&award,24.*g.s,&strong_font)/g.s).clamp(45.,220.);
        let award_icon=if ps{28.}else{0.};
        let x=1384.-(24.+sw+30.+aw+award_icon)/2.;
        a.glyph(if unlocked{CHECK}else{LOCK},x,610.,20.,if unlocked{accent}else{muted},0);
        a.text(status,x+26.,600.,sw+5.,40.,21.,if unlocked{accent}else{muted},false,0);
        let award_x=x+26.+sw+25.;
        if ps{a.glyph(TROPHY,award_x,610.,20.,tier_color(grade(id)),if unlocked{255}else{0});}
        a.text(&award,award_x+award_icon,600.,aw+5.,40.,24.,if ps{tier_color(grade(id))}else{fg},true,0);
        if unlocked{a.text(&date_utc(observed(p,id)),909.,639.,950.,38.,17.,muted,false,DT_CENTER);}
        else if id<LIST.len()&&p.items[id].pct>0{a.text(&format!("{}%",p.items[id].pct),909.,639.,950.,38.,18.,muted,false,DT_CENTER);}
    }
    let fraction=earned as f32/count.max(1) as f32;
    label(&mut a,&title_font,l[7],908.,733.,850.,50.,28.,fg,0,false);
    a.text(&format!("{:.0}%",fraction*100.),1730.,733.,144.,50.,28.,accent,true,DT_RIGHT);
    a.rect(908.,792.,966.,6.,3.,alpha(0xEED5F4,43));
    if earned>0{a.rect(908.,792.,966.*fraction,6.,3.,rgb(0xEA95C9));}
    if !ps{
        let (cx,cy)=(g.x+924.*g.s,g.y+850.*g.s);
        a.c.ring(cx,cy,14.5*g.s,1.8*g.s,accent);
        label(&mut a,&strong_font,"G",910.,835.,28.,30.,18.,accent,DT_CENTER,false);
        a.text(&format!("{score} / {}",crate::data::total_score()),949.,822.,291.,56.,31.,fg,true,0);
        a.text("Gamerscore",908.,873.,332.,30.,18.,muted,false,0);
    }else{
        // Trophy mode keeps the same platinum and grade policy as the old hub.
        let mut counts=[usize::from(n==LIST.len()),0,0,0];
        for id in 0..LIST.len(){if done(p,id){counts[grade(id)]+=1;}}
        for(i,value)in counts.iter().enumerate(){
            let x=908.+i as f32*80.;
            a.glyph(TROPHY,x,837.,23.,tier_color(i),if *value>0{255}else{0});
            a.text(&value.to_string(),x+28.,822.,46.,56.,24.,fg,true,0);
            label(&mut a,&regular,pause_grade_name(i),x,876.,78.,25.,16.,muted,0,false);
        }
    }
    a.text(&format!("{earned} / {count}"),1250.,822.,332.,56.,31.,fg,true,0);
    a.text(l[3],1250.,873.,332.,30.,18.,muted,false,0);
    if let Some(played)=hub.playtime_display(){
        label(&mut a,&strong_font,&played,1590.,822.,284.,56.,31.,fg,0,false);
        a.text(l[8],1590.,873.,284.,30.,18.,muted,false,0);
    }
    let primary=selected.map(|id|if hub.pins.contains(&id){l[10]}else{l[9]});
    footer(&mut a,hub,primary,l[11],select,back,controller);
    if hub.save_error{a.text(l[14],47.,970.,759.,28.,17.,accent,false,0);}
    a.c.finish();Some(a.c)
}

#[cfg(test)]
mod tests{
    use super::*;
    #[test]fn kept_background_matches_a_fresh_one(){
        let mut light=Theme::builtin();light.panel.background.from=Color{r:230,g:214,b:233,a:255};
        let mut turned=light.clone();turned.panel.background.angle+=45.;
        let dark=Theme::builtin();
        for (theme,w,h) in [(&dark,192,108),(&dark,192,108),(&light,192,108),(&turned,192,108),(&turned,108,192),(&dark,192,108)]{
            let (Some(mut kept),Some(mut fresh))=(Canvas::new(w,h),Canvas::new(w,h)) else{panic!("canvas")};
            themed_background(&mut kept,theme);paint_themed_background(&mut fresh,theme);
            assert!(kept.px()==fresh.px());assert!(kept.mask==fresh.mask);
            assert!(kept.mask.iter().all(|&m|m==255));
        }
    }
}
