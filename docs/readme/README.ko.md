https://github.com/user-attachments/assets/c827f059-cfd7-4f6a-bed3-8b00411a7220

<p align="center">
  <strong>Windows 11·10용 무료 오픈 소스 Stardock Fences 대안.</strong><br>
  유리 펜스에 파일을 모으고 탭으로 프로젝트를 전환하세요. 내장 CLI로 AI 에이전트에게 배치, 모양, 자동 정리 규칙 설정도 맡길 수 있습니다.
</p>

<p align="center">
  <a href="https://pecofence.jiang.jp/ko/"><strong>공식 웹사이트</strong></a>
  &nbsp;·&nbsp; <a href="#pecofence-시작하기"><strong>PecoFence 시작하기 →</strong></a>
  &nbsp;·&nbsp; <a href="#원하는-바탕-화면을-ai에게-말해-보세요"><strong>AI + CLI</strong></a>
  &nbsp;·&nbsp; <a href="#실제-동작-보기">실제 동작 보기</a>
  &nbsp;·&nbsp; <a href="../README.md">문서</a>
</p>

<p align="center">
  <a href="../../README.md">English</a>
  &nbsp;·&nbsp; <a href="README.zh-CN.md">简体中文</a>
  &nbsp;·&nbsp; <a href="README.zh-TW.md">繁體中文</a>
  &nbsp;·&nbsp; <a href="README.ja.md">日本語</a>
  &nbsp;·&nbsp; <strong>한국어</strong>
  &nbsp;·&nbsp; <a href="README.de.md">Deutsch</a>
  &nbsp;·&nbsp; <a href="README.fr.md">Français</a>
  &nbsp;·&nbsp; <a href="README.es.md">Español</a>
  &nbsp;·&nbsp; <a href="README.pt-BR.md">Português (Brasil)</a>
  &nbsp;·&nbsp; <a href="README.ru.md">Русский</a>
  &nbsp;·&nbsp; <a href="README.it.md">Italiano</a>
</p>

---

<a id="ai에게-정리를-맡기세요"></a>

## 원하는 바탕 화면을 AI에게 말해 보세요

**CLI 내장. AI 에이전트에게 바로 맡기세요.**

바탕 화면을 어떻게 쓰고 싶은지 AI 에이전트에게 알려 주세요. 함께 제공되는 `pecofence-cli`로 Claude Code, Codex, Cursor가 현재 설정을 읽고 PecoFence에 바로 변경 사항을 적용합니다.

- **말로 요청하고 바로 설정하세요.** 테마, 불투명도, 아이콘 크기, 앱 전체 설정을 바꾸거나 모든 펜스를 한 번에 조정할 수 있습니다.
- **한 번 정리하면 이후에는 자동으로.** 프로젝트별 펜스를 만들고 아이콘을 정리하세요. 규칙을 추가하면 새 파일도 자동으로 분류됩니다.
- **마음에 드는 설정을 보관하세요.** 스냅샷으로 펜스 배치를 저장하고, 설정 내보내기/가져오기로 규칙과 배치까지 모두 백업하고 복원할 수 있습니다.

**사용 중인 AI 에이전트로 시작하세요**

PecoFence를 실행한 뒤, 아래 요청을 AI 코딩 에이전트에 붙여 넣으세요.

> pecofence-cli로 내 바탕 화면을 설정해 주세요. 먼저 pecofence-cli skill과 pecofence-cli describe를 읽고 현재 설정과 펜스를 확인해 주세요. 변경하기 전에 설정을 백업하고, 다크 모드로 바꾼 다음 모든 펜스를 좀 더 투명하게 해 주세요.

CLI는 앱에 포함되어 있습니다. Microsoft Store 버전은 `pecofence-cli`를 PATH에 추가합니다. 포터블 ZIP에서는 에이전트에게 `pecofence-cli.exe`의 전체 경로를 알려 주세요.

<details>
<summary><strong>코딩 에이전트와의 대화 예시</strong></summary>

> 바탕 화면의 PDF를 Docs 펜스에 모으고 새 PDF도 자동으로 넣어 줘. 다크 모드로 바꾸고 펜스를 좀 더 투명하게 해 줘.

```powershell
pecofence-cli config export "$env:USERPROFILE\pecofence-before-ai.json"
pecofence-cli snapshot save before-cleanup
pecofence-cli fence create --title Docs
pecofence-cli rule add --name PDFs --ext pdf --to Docs --index 0
pecofence-cli rule apply
pecofence-cli settings set theme dark
pecofence-cli fence set --all opacity clear
```

</details>

AI와 스크립트를 위한 인터페이스: `describe`는 명령 목록과 JSON Schema를, `skill`은 에이전트 가이드를 출력합니다. JSON 결과로 실제 변경 내용을 확인하고, 구조화된 앱 오류를 바탕으로 다음 작업을 결정할 수 있습니다.

[CLI 시작 가이드 →](../CLI.md#start-with-your-ai-agent)

## 모든 것에 제자리를

<p align="center">
  <img src="../assets/hero-ko.png" alt="PecoFence: 프로젝트 폴더, PDF와 직접 만든 디자인 이미지를 Liquid Glass 펜스에 담았습니다." width="1280">
</p>

## 실제 동작 보기

### 입력만 하면 바로 찾기

**Ctrl + Alt + 스페이스바**를 누른 뒤 입력하세요. 펜스에서 일치하는 파일과 폴더가 바로 나타나고, **Enter**로 엽니다.
중국어 이름은 병음으로도 찾을 수 있습니다. Everything은 무료 파일 검색 프로그램입니다. 설정에서 Everything 검색을
켜면 PC 전체도 함께 검색합니다. 애니메이션에서는 ‘Ctrl 두 번 누르기’를 사용합니다. 이 바로 가기 키는 설정에서 고를 수 있습니다.

![Ctrl을 두 번 누르면 검색 상자와 함께 펜스 미리 보기가 열리고, meet를 입력하면 펜스의 Meeting notes.docx와 Everything이 PC 전체에서 찾은 파일 두 개가 나타나며, 화살표 키로 고른 뒤 Enter로 여는 모습.](../assets/search.gif)

펜스 하나에서만 찾으려면 펜스를 클릭하고 바로 입력하세요. 이름이 맞는 아이콘만 남습니다. **Enter**는 선택된
아이콘을 열고, **↓**는 아이콘으로 이동하며, **Esc**는 모든 아이콘을 다시 보여 줍니다.

### 열기·저장 대화 상자에서 바로 그 폴더로

‘열기’나 ‘다른 이름으로 저장’ 대화 상자에서 파일 탐색기로 갔다가 돌아오면 대화 상자가 탐색기에 열린 폴더로 이동합니다. **Ctrl+G**를 눌러도 그 폴더로 이동하고, 폴더 펜스를 클릭하면 그 펜스의 폴더로 이동합니다. 기본적으로 꺼져 있고, 도움이 될 때 PecoFence가 켤지 물어봅니다.
꺼져 있어도 펜스 미리 보기 검색 결과에서 **Enter**를 누르면 ‘열기’ 대화 상자는 그 파일을 열고, ‘다른 이름으로 저장’ 대화 상자는 그 파일이 있는 폴더로 이동합니다.

![Documents에 있던 ‘열기’ 대화 상자가 파일 탐색기에 갔다가 돌아오면 Contracts 폴더로, Designs 폴더 펜스를 클릭하면 Designs로 이동하는 모습.](../assets/dialog-jump.gif)

### 펜스는 하나, 작업 공간은 여러 개

관련 있는 펜스를 탭으로 묶어 두세요. 클릭 한 번으로 Project에서 Ideas로 넘어가고,
더 넓게 쓰고 싶을 때는 탭을 끌어내어 독립된 펜스로 만들 수 있습니다.

![펜스 두 개를 탭으로 합치고 Project와 Ideas 탭 사이를 전환한 뒤, 탭을 끌어내어 독립된 펜스로 분리하는 모습.](../assets/tabs.gif)

### 단축키 하나로 바탕 화면을 눈앞에

**Ctrl + Alt + 스페이스바**를 누르면 펜스 미리 보기가 열려 현재 앱 위로 펜스가 떠오릅니다.
필요한 파일을 꺼내 쓴 뒤 **Esc**를 누르면 하던 일로 돌아갑니다.

![펜스 미리 보기로 펜스를 앱 위에 띄우고, 바깥을 클릭하거나 파일을 열면 앱으로 돌아가는 모습.](../assets/peek.gif)

### 스스로 채워지는 펜스

스마트 펜스는 저장해 둔 검색의 최신 결과를 보여 줍니다. **최근 7일 다운로드** 같은 템플릿을 고르고 **만들기**를 클릭하면 조건에 맞는 새 파일이 저절로 나타나고, 파일은 원래 자리에 그대로 있습니다.

![펜스 메뉴에서 New smart fence…를 선택하면 작은 창이 열리고, Downloads of the last 7 days 템플릿이 조건을 채우며, Create를 클릭하면 파일 여섯 개가 든 펜스가 바탕 화면에 생기고, 새로 내려받은 파일이 그 안에 저절로 나타나는 모습.](../assets/smart.gif)

### 메모, 할 일 그리고 더 많은 것을 플러그인 스토어에서

**설정 → 도구**에서 필요한 것을 설치하세요. 메모, 시계, 날씨, 할 일, 카운트다운, PC 상태, 클립보드 기록 등이 있습니다. 플러그인은 목록에 적힌 일만 할 수 있고, 모든 버전은 자동 검사와 리뷰를 거칩니다. 예전 메모와 시계는 저절로 플러그인으로 바뀌고, 직접 만든 스크립트가 출력한 텍스트도 지금처럼 펜스에 보여 줄 수 있습니다.

![설정 → 도구에 플러그인 스토어의 플러그인과 각 플러그인이 하는 일이 나와 있고, 바탕 화면의 할 일 플러그인 펜스에는 할 일 두 개가 있으며 그중 하나가 체크되어 있는 모습.](../assets/plugins.png)

사용 설명서에는 [가상 데스크톱마다 펜스](https://pecofence.jiang.jp/ko/manual/#vdesk)([GIF](../assets/vdesk.gif)), [놓은 자리에 그대로 있는 바탕 화면 아이콘](https://pecofence.jiang.jp/ko/manual/#free-place)([GIF](../assets/free-place.gif)), [마지막 작업을 되돌리는 Ctrl+Z](https://pecofence.jiang.jp/ko/manual/#undo)([GIF](../assets/undo.gif))도 나와 있습니다.

<sub><a href="https://pecofence.jiang.jp/ko/manual/">사용 설명서</a>에 있는 애니메이션입니다. GIF는 자동으로 반복 재생됩니다.</sub>

## 작은 디테일이 매일을 편하게

| 기능 | 이렇게 달라집니다 |
| :--- | :--- |
| **AI + CLI** | `pecofence-cli`: **말로 요청하고 바로 설정하세요.** 테마, 불투명도, 아이콘 크기, 앱 전체 설정을 바꾸거나 모든 펜스를 한 번에 조정할 수 있습니다. |
| **정리는 규칙에 맡기세요** | 파일 유형, 확장자, 이름, 와일드카드, 바로 가기 대상, 시간과 크기로 규칙을 정해 두면 새 파일이 알아서 제 펜스를 찾아갑니다. |
| **스마트 펜스** | 검색 결과를 늘 최신으로 보여 주는 펜스. 최근 7일 동안 내려받은 파일이나 1GB보다 큰 파일을 모아 볼 수 있습니다. 파일은 원래 자리에 그대로 있습니다. 펜스에서 Ctrl+F를 누르면 입력하는 대로 걸러 줍니다. |
| **가상 데스크톱마다 펜스** | Windows 가상 데스크톱마다 따로 펜스를 둘 수 있습니다. 데스크톱을 바꾸면 그 데스크톱의 펜스가 서서히 나타납니다. |
| **바탕 화면에 어울리는 유리** | Fluent와 Liquid Glass 테마, 밝은/어두운 모드, 펜스별 색조와 불투명도, 아이콘 색조. |
| **익숙한 파일 다루기** | 파일 탐색기 오른쪽 클릭 메뉴, 끌어서 놓기, 복사/붙여넣기, 다중 선택, 썸네일, 아이콘/목록/자세히 보기. |
| **폴더를 가까이에** | 실제 폴더를 바탕 화면 위에 그대로 올려 두세요. 하위 폴더를 탐색할 수 있고, 변경 사항은 바로 반영됩니다. 마우스의 뒤로 버튼은 상위 폴더로, 앞으로 버튼은 방금 나온 폴더로 돌아갑니다. |
| **필요할 때는 공간을** | 펜스를 제목만 남기고 접어 두고, 마우스를 올리면 펼치세요. 마음에 드는 배치는 잠가 둘 수 있습니다. 바탕 화면을 두 번 클릭하면 펜스가 모두 숨겨지고, 다시 두 번 클릭하면 돌아옵니다. |
| **플러그인 스토어의 도구** | 메모, 시계, 날씨, 할 일, 카운트다운, PC 상태, 클립보드 기록 등을 설정 → 도구에서 설치합니다. 플러그인은 목록에 적힌 일만 할 수 있고, 모든 버전은 자동 검사와 리뷰를 거치며, 새 권한을 요구하지 않는 업데이트는 자동으로 설치됩니다. 직접 만든 스크립트가 출력한 텍스트도 지금처럼 보여 줍니다. [플러그인 직접 만들기](https://github.com/DayuanJiang/PecoFence-plugins) |
| **되돌아갈 길** | 배치 스냅샷, 매일 자동 백업, 설정 내보내기 / 가져오기, 디스플레이 간 펜스 교환. |
| **설정 찾기** | 설정 창 위쪽의 상자(Ctrl+F)에 입력하면 어떤 설정이든 찾을 수 있습니다. 설정 이름의 일부는 물론, 흔히 쓰는 다른 이름으로도 찾아집니다. |
| **가볍고 빠르게** | Rust로 만든 네이티브 앱. 대기 중 메모리 사용량은 작업 관리자 기준 약 2~5 MB에 불과합니다. WebView2 설정 화면은 열 때만 로드됩니다. |

자동 정리 규칙은 파일을 원래 위치에 그대로 둡니다. 직접 파일을 옮길 때는
파일 탐색기에서처럼 실제 파일이 이동합니다.

[전체 기능 목록 보기 →](../FEATURES.md)

## PecoFence 시작하기

<a href="https://apps.microsoft.com/detail/9MV6WG3XNWSX?mode=direct"><img src="https://get.microsoft.com/images/ko%20dark.svg" alt="Microsoft Store에서 받기" width="200"></a>

Microsoft Store 버전은 Microsoft가 서명하고 자동으로 업데이트되며 SmartScreen 경고가 나타나지 않습니다. 같은 앱을 다음 방법으로도 설치할 수 있습니다.

- **포터블 ZIP**: 이 저장소의 **Releases** 페이지에서 `pecofence-v<버전>-x64-portable.zip`을 다운로드하고, **ZIP 전체**를 한 폴더에 풀어 `pecofence.exe`를 실행합니다.
- **설치 프로그램**: 같은 페이지의 `pecofence-v<버전>-x64-setup.exe`는 현재 사용자에게만 설치되며 시작 메뉴 항목과 제거 프로그램이 추가됩니다.
- **winget**: `winget install DayuanJiang.PecoFence`로 포터블 빌드를 설치할 수 있고, SmartScreen 경고도 나타나지 않습니다.

<details>
<summary><strong>요구 사항, 설정 위치, 알아 두면 좋은 점</strong></summary>

- Windows 10 1809 이상(Microsoft Store 버전은 2004 이상) 또는 Windows 11 22H2 이상에서 동작합니다. 설정 화면에는 Microsoft Edge WebView2 Runtime이 필요합니다. Windows 11에는 포함되어 있고, Windows 10에서 설정이 열리지 않으면 Microsoft 사이트에서 설치하세요.
- 처음 실행하면 선택한 언어로 “프로그램”, “폴더”, “파일 및 문서”, “바탕 화면” 펜스가 만들어집니다. 종료하면 Windows 바탕 화면 아이콘이 다시 표시됩니다.
- 설정은 `%APPDATA%\PecoFence\config.json`에 저장됩니다. `--portable`로 실행하면 실행 파일 옆의 `config` 폴더에 보관합니다. 실행 파일 옆에 이름이 `.portable`인 빈 파일을 두어도 마찬가지입니다.
- 포터블 빌드와 설치 프로그램은 코드 서명이 되어 있지 않습니다. 첫 실행 때 Windows SmartScreen이 나타나면 **추가 정보 → 실행**을 선택하세요.

[포터블 버전 안내](../PORTABLE.md) · [언어 안내](../LOCALIZATION.md) · [Windows 설치 버전 안내](../INSTALLER.md)

</details>

## 직접 빌드하고, 내 것으로

PecoFence는 Apache 2.0 라이선스로 공개되어 있습니다. 더 정확한 번역 한 줄부터 더 나은
바탕 화면 상호작용까지, 어떤 기여든 환영합니다.

[기여하기](../../CONTRIBUTING.md) · [번역 개선하기](../LOCALIZATION.md) · [개발 가이드](../DEVELOPMENT.md)

## Code signing policy

코드 서명은 [SignPath.io](https://about.signpath.io/)가 무료로 제공하고, 인증서는 [SignPath Foundation](https://signpath.org/)이 발급합니다.

- 커밋 및 리뷰: [Dayuan Jiang](https://github.com/DayuanJiang)
- 서명 승인: [Dayuan Jiang](https://github.com/DayuanJiang)

이 저장소의 버전 태그에서 GitHub Actions가 빌드한 파일만 서명합니다. 서명할 때마다 직접 승인합니다.

**개인정보:** PecoFence는 GitHub에서 업데이트를 확인하고 [사용 통계](../USAGE_STATS.md)를 PecoFence 서비스로 보냅니다. 둘 다 **설정 › 정보**에서 끌 수 있습니다. 업데이트를 확인할 때는 GitHub API에 연결합니다. GitHub에서 응답이 없을 때에만 PecoFence 웹사이트(pecofence.jiang.jp)에 연결합니다. 이때 요청 자체(PecoFence 버전 번호 포함) 외에는 아무것도 보내지 않습니다. **피드백**에서 보낸 내용은 PecoFence 피드백 서비스로 전달됩니다. 설정 창은 Microsoft Edge WebView2로 실행되며 [Microsoft 개인정보처리방침](https://privacy.microsoft.com/privacystatement)이 적용됩니다.

---

**돌아오고 싶어지는 바탕 화면을 위해.**  
[Apache 2.0 라이선스](../../LICENSE) · [타사 고지](../../third_party/README.md)
