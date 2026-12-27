# Публикация на GitHub

Репозиторий: <https://github.com/4epeno4ek-eng/herobora> — опубликован, релиз `v1.3.0` создан.

В репозитории есть всё для публикации и развития: CI, релизный workflow, шаблоны Issue/PR, лицензия и документация. Эта инструкция пригодится для форка, повторной публикации или выпуска следующих версий. Правила для ИИ-ассистентов вынесены в [`AGENTS.md`](../AGENTS.md).

## Что коммитить, а что нет

В Git попадают исходники, ресурсы, документация и файлы GitHub. **Не коммитятся** (перечислены в `.gitignore`):

- `target/` — результаты сборки Cargo;
- `dist/` — локальная копия готового exe;
- `*.log`, временные файлы, `*.zip`.

Готовый `Herobora.exe` публикуется не в Git, а в **GitHub Releases** — его собирает workflow `.github/workflows/release.yml`.

## Первая публикация (для форка или нового репозитория)

Если вы публикуете проект в новый репозиторий и Git ещё не установлен, подойдёт любой из вариантов:

- **Git for Windows** — <https://git-scm.com/download/win> (обычный установщик);
- **GitHub Desktop** — <https://desktop.github.com> (графический клиент, сам установит Git);
- **портативный Git** — архив MinGit с <https://github.com/git-for-windows/git/releases> (распаковать в любую папку, устанавливать не нужно).

Команды из корня проекта (PowerShell или Git Bash):

```powershell
git init -b main
git add .
git commit -m "Herobora 1.3.0: публикация проекта"
git remote add origin https://github.com/4epeno4ek-eng/herobora.git
git push -u origin main
```

При первом `push` Git попросит войти в GitHub (через браузер или Personal Access Token). Альтернатива без командной строки — GitHub Desktop: `File → Add local repository` → выбрать папку проекта → `Publish repository` (снять галочку «Keep this code private», если репозиторий уже создан — указать существующий remote).

После первой публикации:

1. Откройте **Actions** и убедитесь, что workflow **CI** прошёл зелёным.
2. В настройках репозитория (`Settings → General`) заполните **Description** и **Topics**: `windows`, `rust`, `keyboard-layout`, `productivity`, `tray-app`.
3. В `Settings → General → Social preview` загрузите `docs/social-preview.png`.
4. При необходимости включите **Private vulnerability reporting** (`Settings → Security`).

## Релиз

Релиз создаётся автоматически при отправке тега вида `v*` (для текущего репозитория релиз `v1.3.0` уже опубликован):

```powershell
git tag -a v1.3.0 -m "Herobora 1.3.0"
git push origin v1.3.0
```

Workflow **Release** (`.github/workflows/release.yml`):

1. запускает `cargo test --locked` и `cargo build --release --locked` на `windows-latest`;
2. упаковывает `Herobora.exe`, `README.md`, `CHANGELOG.md`, `LICENSE` в `Herobora-windows-x64.zip`;
3. создаёт GitHub Release с тегом `v1.3.0`, прикрепляет `Herobora-windows-x64.zip` и `Herobora.exe`, генерирует заметки.

Если шаг создания релиза завершился ошибкой `403 Resource not accessible by integration`, откройте `Settings → Actions → General → Workflow permissions` и разрешите **Read and write permissions** (или используйте PAT в секрете). В самом workflow уже указано `permissions: contents: write`.

Проверить, что тег и версия совпадают, можно по свойствам exe: `FileVersion` / `ProductVersion` должны начинаться с `1.3.0+`. Идентификатор после `+` вычисляется автоматически из содержимого исходников (`build.rs`) и может отличаться от локального, если отличаются переводы строк или версия `Cargo.lock`.

## Как выпускать следующие версии

1. Для исправлений увеличьте `patch`, для новых возможностей — `minor` в `Cargo.toml` (например, `1.3.0` → `1.3.1` или `1.4.0`).
2. Добавьте запись в `CHANGELOG.md` (дата, что добавлено/исправлено).
3. Соберите локально и обновите примеры версии в `README.md` / `README.en.md` (номер сборки — в окне настроек или в свойствах exe):

   ```powershell
   cargo fmt --all -- --check
   cargo clippy --all-targets --locked -- -D warnings
   cargo test --locked
   cargo build --release --locked
   ```

4. Закоммитьте изменения, создайте тег и отправьте его:

   ```powershell
   git add .
   git commit -m "Release v1.2.3"
   git tag -a v1.2.3 -m "Herobora 1.2.3"
   git push origin main
   git push origin v1.2.3
   ```

5. Убедитесь, что workflow **Release** завершился успешно и в разделе **Releases** появился новый выпуск.

## Ссылки в README

README использует относительные ссылки (`../../releases/latest`, `docs/...`, `assets/...`), поэтому они работают в любом репозитории без привязки к имени владельца. Если захотите добавить бейдж статуса CI, после публикации вставьте в начало `README.md`:

```markdown
[![CI](https://github.com/4epeno4ek-eng/herobora/actions/workflows/ci.yml/badge.svg)](https://github.com/4epeno4ek-eng/herobora/actions/workflows/ci.yml)
```
