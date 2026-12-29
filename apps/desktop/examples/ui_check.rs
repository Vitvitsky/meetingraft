// Проверяет встроенный WebView независимо от разрешений на снимки экрана.
use std::{sync::mpsc, thread, time::Duration};
use tauri::{Manager, WebviewWindow};

fn evaluate(window: &WebviewWindow, script: &str) -> Result<String, String> {
    let (send, receive) = mpsc::channel();
    window
        .eval_with_callback(script, move |result| {
            let _ = send.send(result);
        })
        .map_err(|error| error.to_string())?;
    receive
        .recv_timeout(Duration::from_secs(5))
        .map_err(|error| error.to_string())
}

fn check(window: &WebviewWindow) -> Result<(), String> {
    for _ in 0..50 {
        if evaluate(
            window,
            "document.querySelectorAll('.library nav button').length",
        )
        .as_deref()
            == Ok("7")
        {
            break;
        }
        thread::sleep(Duration::from_millis(100));
    }
    if std::env::var_os("MEETINGRAFT_CHECK_LIBRARY").is_some() {
        let mut ready = false;
        for _ in 0..50 {
            if evaluate(
                window,
                "!!document.querySelector('.library-detail[data-ready=true]')",
            )? == "true"
            {
                ready = true;
                break;
            }
            thread::sleep(Duration::from_millis(100));
        }
        let count = evaluate(
            window,
            "document.querySelectorAll('.library-rows button').length",
        )?;
        println!("Встреч в окне: {count}");
        if !ready || count == "0" {
            return Err("Не удалось открыть библиотеку".into());
        }
        if std::env::var_os("MEETINGRAFT_CHECK_SUMMARIES").is_some() {
            evaluate(
                window,
                "document.querySelector('.library nav button:nth-child(2)').click();true",
            )?;
            for selector in [
                ".open-editor + button",
                ".summary-list button:nth-child(7)",
                ".mr-dialog button[aria-label='Закрыть']",
            ] {
                if selector.starts_with(".mr-dialog")
                    && std::env::var_os("MEETINGRAFT_CHECK_LAN").is_some()
                {
                    let verified = r#"!!document.querySelector('.summary select option[value="@lan"]') && document.querySelector('.summary select').value !== '@lan'"#;
                    if evaluate(window, verified)? != "true" {
                        return Err("Проверьте сетевую модель и локальное назначение".into());
                    }
                    println!("Сетевая модель доступна без автоматического выбора");
                }
                let script = format!(r#"!!document.querySelector("{selector}")"#);
                for _ in 0..50 {
                    if evaluate(window, &script)? == "true" {
                        break;
                    }
                    thread::sleep(Duration::from_millis(100));
                }
                if evaluate(window, &script)? != "true" {
                    return Err(format!("Нет элемента {selector}"));
                }
                evaluate(
                    window,
                    &format!(r#"document.querySelector("{selector}").click();true"#),
                )?;
            }
            println!("Открыты шаблоны для расшифровки без генерации");
        }
        if std::env::var_os("MEETINGRAFT_CHECK_EDITOR").is_some() {
            evaluate(
                window,
                "document.querySelector('.library nav button:nth-child(4)').click();true",
            )?;
            for selector in [
                ".open-editor",
                ".tr-row",
                ".transcript button[aria-label='К встрече']",
            ] {
                let script = format!(r#"!!document.querySelector("{selector}")"#);
                for _ in 0..50 {
                    if evaluate(window, &script)? == "true" {
                        break;
                    }
                    thread::sleep(Duration::from_millis(100));
                }
                if evaluate(window, &script)? != "true" {
                    return Err("Редактор не открыл реплики".into());
                }
                if selector != ".tr-row" {
                    evaluate(
                        window,
                        &format!(r#"document.querySelector("{selector}").click();true"#),
                    )?;
                }
                thread::sleep(Duration::from_millis(250));
            }
            println!("Редактор открыл версию с репликами");
        }
        if std::env::var_os("MEETINGRAFT_CHECK_LAB").is_some() {
            evaluate(
                window,
                "document.querySelector('.library nav button:nth-last-child(3)').click();true",
            )?;
            let script = "document.querySelectorAll('.lab .lab-choices button').length >= 2";
            for _ in 0..50 {
                if evaluate(window, script)? == "true" {
                    break;
                }
                thread::sleep(Duration::from_millis(100));
            }
            if evaluate(window, script)? != "true" {
                return Err("Не удалось открыть список моделей Лаборатории".into());
            }
            println!("Лаборатория открыта, модели доступны");
            if std::env::var_os("MEETINGRAFT_CHECK_WINDOWS").is_some() {
                let open = r#"[...document.querySelectorAll('.lab-history')].find(b=>b.textContent.includes('окна 15 с') && b.textContent.includes('окна 30 с'))?.click();true"#;
                evaluate(window, open)?;
                let ready = r#"!!document.querySelector('.lab select[aria-label="Пропущенные реплики"]') && document.querySelectorAll('.lab-speed tbody tr').length>=2"#;
                for _ in 0..50 {
                    if evaluate(window, ready)? == "true" {
                        break;
                    }
                    thread::sleep(Duration::from_millis(100));
                }
                if evaluate(window, ready)? != "true" {
                    return Err("Нет сравнения окон с фильтром пропусков".into());
                }
                println!("Сравнение окон и фильтр пропусков доступны");
                evaluate(
                    window,
                    r#"[...document.querySelectorAll('.lab button')].find(b=>b.textContent.includes('К прогонам')).click();true"#,
                )?;
                for _ in 0..50 {
                    if evaluate(window, "!!document.querySelector('.lab-browse')")? == "true" {
                        break;
                    }
                    thread::sleep(Duration::from_millis(100));
                }
            }
            evaluate(window, "document.querySelector('.lab-browse').click();true")?;
            let ready = "!!document.querySelector('.dataset .dataset-bar')";
            for _ in 0..50 {
                if evaluate(window, ready)? == "true" {
                    break;
                }
                thread::sleep(Duration::from_millis(100));
            }
            if evaluate(window, ready)? != "true" {
                return Err("Не удалось загрузить выборку".into());
            }
            println!("Выборка загружена без экспорта");
            evaluate(
                window,
                "document.querySelector('.training-open').click();true",
            )?;
            let script = "document.querySelector('.training')?.dataset.ready==='true'";
            for _ in 0..50 {
                if evaluate(window, script)? == "true" {
                    break;
                }
                thread::sleep(Duration::from_millis(100));
            }
            if evaluate(window, script)? != "true" {
                return Err("Не удалось открыть историю обучения".into());
            }
            println!("Экран дообучения открыт без запуска эксперимента");
        }
        evaluate(
            window,
            "document.querySelector('.library nav button:nth-last-child(2)').click();true",
        )?;
        let mut loaded = false;
        for _ in 0..50 {
            if evaluate(
                window,
                "document.querySelectorAll('.models .model-box select').length",
            )? == "3"
            {
                loaded = true;
                break;
            }
            thread::sleep(Duration::from_millis(100));
        }
        if !loaded {
            return Err("Не удалось загрузить назначения моделей".into());
        }
        println!("Назначения загружены. Доступно вариантов Whisper: {}", evaluate(window, "document.querySelectorAll('.models select[aria-label=\"Живые субтитры\"] option:enabled').length-1")?);
    }
    // После возврата из редактора библиотека ещё может обновлять список.
    for _ in 0..50 {
        if evaluate(
            window,
            "!!document.querySelector('.library nav button:last-child:enabled')",
        )? == "true"
        {
            break;
        }
        thread::sleep(Duration::from_millis(100));
    }
    evaluate(
        window,
        "document.querySelector('.library nav button:last-child:enabled').click();true",
    )?;
    let demo = "!!document.querySelector('nav button[aria-current=page]')";
    for _ in 0..50 {
        if evaluate(window, demo)? == "true" {
            break;
        }
        thread::sleep(Duration::from_millis(100));
    }
    if evaluate(window, demo)? != "true" {
        return Err("Демо UI Kit не открылось".into());
    }
    let initial = evaluate(window, "document.querySelector('.mr')?.dataset.theme")?;
    let restore = match initial.as_str() {
        "\"system\"" => 0,
        "\"light\"" => 1,
        "\"dark\"" => 2,
        _ => return Err(format!("Оболочка не загрузилась: {initial}")),
    };
    let result = check_screens(window);
    evaluate(
        window,
        &format!("document.querySelectorAll('.appearance button')[{restore}].click();true"),
    )?;
    thread::sleep(Duration::from_millis(200));
    result
}

fn check_screens(window: &WebviewWindow) -> Result<(), String> {
    for (mode, color) in [(1, "rgb(255, 255, 255)"), (2, "rgb(17, 21, 27)")] {
        evaluate(
            window,
            &format!("document.querySelectorAll('.appearance button')[{mode}].click();true"),
        )?;
        thread::sleep(Duration::from_millis(300));
        for index in 0..6 {
            evaluate(
                window,
                &format!("document.querySelectorAll('nav button')[{index}].click();true"),
            )?;
            thread::sleep(Duration::from_millis(150));
            let report = evaluate(
                window,
                r#"(() => {
              const main = document.querySelector('main');
              return [
                document.querySelector('main h1')?.innerText,
                getComputedStyle(document.querySelector('.mr')).backgroundColor,
                document.querySelector('.appearance-error')?.innerText ?? '',
                main.scrollWidth - main.clientWidth,
                [...document.querySelectorAll('nav button')].findIndex(x => x.ariaCurrent === 'page')
              ]
            })()"#,
            )?;
            println!("{report}");
            if !report.contains(color)
                || !report.ends_with(&format!(",\"\",0,{index}]"))
                || report.starts_with("[null")
            {
                return Err("Проверьте тему, навигацию и ширину окна".into());
            }
        }
    }
    Ok(())
}

fn main() {
    let builder = if std::env::var_os("MEETINGRAFT_CHECK_LIBRARY").is_some() {
        meetingraft_desktop::builder()
    } else {
        tauri::Builder::default()
    };
    builder
        .setup(|app| {
            let handle = app.handle().clone();
            let window = app.get_webview_window("main").unwrap();
            thread::spawn(move || {
                let code = match check(&window) {
                    Ok(()) => 0,
                    Err(message) => {
                        eprintln!("{message}");
                        1
                    }
                };
                handle.exit(code);
            });
            Ok(())
        })
        .run(tauri::generate_context!())
        .expect("Не удалось проверить оболочку");
}
