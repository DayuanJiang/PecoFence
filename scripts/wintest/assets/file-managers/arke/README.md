# Arke

With PecoFence's **Jump in file dialogs** (Settings › Peek and search), an Open or Save dialog goes
to the folder that is open in Arke: switch to Arke, switch back to the dialog, and it is
there. Ctrl+G in the dialog does it at any time. The plugin has no fence on the desktop.

With a split tab it is the pane you used last. Home, This PC, a search and an archive have no folder: the
dialog stays where it is. Reading the answer comes from the work of @bq732 for PecoFence (pull
request 371). Tried with Arke 0.15.0.

## What it does

- When a dialog is about to jump, PecoFence asks the Arke window you used last which folder it
  shows. The question is a fixed text (`ask` in `plugin.json`): it reads Arke's state and changes nothing.
- `main.js` reads the folder from the answer. It can do nothing else: no network, no files, no
  programs, and it does not run between two jumps.
- Nothing is saved or sent.

The interface of Arke: [docs/integration.md](https://github.com/Koimsurai/Arke/blob/main/docs/integration.md), the `state` command.

## Answers

What Arke really answered, and the folder in it (the checks run `main.js` on these):

```json answers
[
  {"answer":"{\"v\":1,\"windows\":[{\"hwnd\":\"0xC026A\",\"active\":true,\"tabs\":[{\"active\":false,\"panes\":[{\"active\":true,\"location\":{\"kind\":\"folder\",\"path\":\"C:\\\\pf\\\\run\\\\demo\\\\Old tab\"}}]},{\"active\":true,\"panes\":[{\"active\":false,\"location\":{\"kind\":\"folder\",\"path\":\"C:\\\\pf\\\\run\\\\demo\\\\工作\"}},{\"active\":true,\"location\":{\"kind\":\"folder\",\"path\":\"C:\\\\pf\\\\run\\\\demo\\\\report\"}}]}]}]}","window":787050,"folder":"C:\\pf\\run\\demo\\report"},
  {"answer":"{\"v\":1,\"windows\":[{\"hwnd\":\"0xC026A\",\"active\":true,\"tabs\":[{\"active\":false,\"panes\":[{\"active\":true,\"location\":{\"kind\":\"folder\",\"path\":\"C:\\\\pf\\\\run\\\\demo\\\\Old tab\"}}]},{\"active\":true,\"panes\":[{\"active\":false,\"location\":{\"kind\":\"folder\",\"path\":\"C:\\\\pf\\\\run\\\\demo\\\\工作\"}},{\"active\":true,\"location\":{\"kind\":\"home\"}}]}]}]}","window":787050,"folder":null}
]
```

---

# Arke

打开 PecoFence 的「对话框跳转」（设置 › 速览与搜索）以后，“打开”和“保存”对话框可以跳到 Arke 里打开的文件夹：
切到 Arke，再切回对话框，它就到了那里。在对话框里随时按 Ctrl+G 也可以。这个插件在桌面上没有栅栏。

一个标签页分成两栏时，用的是您刚用过的那一栏。主页、此电脑、搜索结果和压缩包没有对应的文件夹，对话框会留在原地。读取回答的办法来自 @bq732 为 PecoFence 写的代码（pull request 371）。用 Arke 0.15.0 试过。

它只在对话框要跳转时询问您刚用过的那个 Arke 窗口开着哪个文件夹，然后读出回答里的路径。它不联网，不读写文件，
不启动程序，也不保存任何内容。
