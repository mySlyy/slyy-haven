# Slyy Haven on your Mac

Slyy Haven lets the apps on your Mac, such as Mailr, use AI on your own Slyy server. You decide which apps may do so.

You need a Mac with an Apple chip (M1 or newer) and macOS 13 or later.

## Install

1. Open the file **SlyyHaven.dmg** you downloaded.
2. Drag **Slyy Haven** onto the **Applications** folder next to it.
3. Open **Slyy Haven** from your Applications folder. macOS asks whether you want to open an app from the internet. Click **Open**.
4. Click **Set Up Haven**. macOS tells you that Slyy Haven was added as a background item. That is expected.

## Connect

1. Ask the person who runs your Slyy server for a **pairing code**. It usually starts with `slyy_`, works once and only for a few minutes.
2. Copy the whole code, click **Paste** in Slyy Haven and check that the server shown is yours.
3. Click **Connect**. If macOS asks whether Slyy Haven may find devices on your local network, click **Allow**.

When Haven shows **Connected**, you are done. You can close the window: Haven works in the background and starts when you log in.

## Allow an app

The first time an app wants to use AI, Slyy Haven opens and asks you. Click **Allow** or **Don’t Allow**.

An app you allow can send what you are working on to your Slyy server. If it also asks for the assistant, the assistant can search and read content in that app to do your tasks. The server may pass it on to an AI service on the internet. The person who runs the server chooses which one; ask them if you want to know. Haven passes the content on and does not keep it.

To change your mind later, open Slyy Haven:

- **Remove** takes an app's permission away at once.
- **Let It Ask Again** gives an app you refused another chance. Otherwise it cannot ask again for 24 hours.

## If something does not work

| What you see | What to do |
| --- | --- |
| The pairing code has expired or is not accepted | Ask for a new code. A code works only once. |
| This code needs a newer version of Haven | Install the current Slyy Haven, then paste the code again. |
| Haven cannot reach the server, or shows **Not connected** | Check your internet connection. Connect to your VPN or company network if you normally need it. Then check System Settings, Privacy & Security, Local Network: Slyy Haven must be on. |
| This Mac cannot confirm that the server is genuine | Do not try to work around it. Click **Copy Details** and send them to the person who runs the server. |
| This Mac is no longer connected | Somebody removed the Mac at the server. Ask for a new pairing code and click **Connect Again**. |
| Your server has changed | Ask the person who runs the server whether that is expected before you connect again. |
| Haven is turned off | Click **Open Login Items Settings** and turn Slyy Haven on. |
| Haven could not start | Click **Try Again**. If that does not help, restart your Mac. |

Haven reconnects by itself after a network change, after sleep and when the server restarts.

## Update

Download the new SlyyHaven.dmg. Quit Slyy Haven if its window is open. Drag Slyy Haven onto Applications, click **Replace**, and open it once. Your connection and your permissions stay.

## Uninstall

Open Slyy Haven, choose **Slyy Haven > Uninstall Slyy Haven…** from the menu bar and confirm. This removes Haven, its settings and its permissions from your Mac. Then ask the person who runs your Slyy server to remove this Mac there as well.
