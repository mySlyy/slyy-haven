# Slyy Haven on your Mac

Slyy Haven lets the apps on your Mac use AI on your Slyy server. In Slyy Mailr, for example, you can ask about an email or have a reply drafted. The server belongs to your company or to you, and you decide which apps may use it.

You need a Mac with an Apple chip (M1 or newer) and macOS 13 or later.

## Install

Slyy Mailr and Slyy Writer bring Slyy Haven along. Look into your Applications folder: if **Slyy Haven** is there, open it and go on with [Connect](#connect). Otherwise:

1. Download **SlyyHaven.dmg** and open it. The person who runs your Slyy server tells you where to get it.
2. Drag **Slyy Haven** onto the **Applications** folder next to it.
3. Open **Slyy Haven** from your Applications folder. macOS asks whether you want to open an app from the internet. Click **Open**.
4. Click **Set Up Haven**. macOS tells you that Slyy Haven was added as a background item. That is expected.

## Connect

1. Ask the person who runs your Slyy server for a **pairing code** and the name of the server. The code usually starts with `slyy_`, works once and only for a few minutes.
2. Copy the whole code, click **Paste** in Slyy Haven and check that it shows the same server name.
3. Click **Connect**. If macOS asks whether Slyy Haven may find devices on your local network, click **Allow**.

When Haven shows **Connected**, you can close the window: Haven works in the background and starts when you log in.

## Allow an app

1. Use AI in an app. In Slyy Mailr, open an email and type a question in **Ask Haven about this mail…**
2. The first time, Slyy Haven opens and asks you. Click **Allow** or **Don’t Allow**.
3. Go back to the app. It continues by itself, you do not have to ask again.

An app you allow can send what you are working on to your Slyy server. If it also asks for the assistant, the assistant can search and read content in that app to do your tasks. In Slyy Mailr that is all your email. It only makes suggestions: nothing is sent or changed until you confirm. The server may pass it on to an AI service on the internet. The person who runs the server chooses which one; ask them if you want to know. Haven passes the content on and does not keep it.

To change your mind later, open Slyy Haven:

- **Remove Permission** takes an app's permission away at once. The app itself stays on your Mac. An app you deleted stays in the list as **Allowed, but not installed** until you do this.
- **Let It Ask Again** gives an app you refused another chance. Otherwise it cannot ask again for 24 hours.

## If something does not work

| What you see | What to do |
| --- | --- |
| The pairing code has expired or is not accepted | Ask for a new code. A code works only once. |
| This code needs a newer version of Haven | Install the current Slyy Haven, then paste the code again. |
| Haven cannot reach the server, or shows **Not connected** | Check your internet connection. Connect to your VPN or company network if you normally need it. If the server is in your home or office network, turn on Slyy Haven in System Settings under Privacy & Security, Local Network. If that does not help, ask the person who runs the server. |
| This Mac cannot confirm that the server is genuine, or it is not the server the code was made for | Do not try to work around it. Click **Copy Details** and send them to the person who runs the server. |
| This Mac is no longer connected | Somebody removed the Mac at the server. Ask for a new pairing code and click **Enter New Code**. |
| Your Slyy server has changed | Ask the person who runs the server whether that is expected, and for a new pairing code. Then click **Enter New Code**. |
| Haven is turned off | Click **Open Login Items Settings** and turn Slyy Haven on. |
| Haven could not start | Click **Try Again**. If that does not help, restart your Mac. |

Haven reconnects by itself after a network change, after sleep and when the server restarts.

If your Mac is lost or stolen, tell the person who runs your Slyy server at once.

## Update

Your Slyy apps update Haven when they start. To do it yourself, download the new SlyyHaven.dmg. Quit Slyy Haven if its window is open. Drag Slyy Haven onto Applications, click **Replace**, and open it once. Your connection and your permissions stay.

## Uninstall

Open Slyy Haven, choose **Slyy Haven > Uninstall Slyy Haven…** from the menu bar and confirm. This removes Haven from your Mac, with its settings, its permissions and its key to the server. If you open another Slyy app later, it installs Haven again, and you have to connect it again.
