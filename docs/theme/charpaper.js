// Beside the GitHub button: a way back to the landing page, and to the same page in the other
// language. The Russian book is built into ru/ inside the English one, page for page.
(() => {
    const buttons = document.querySelector(".right-buttons");
    if (!buttons) return;
    const root = new URL(path_to_root, location.href);
    const russian = document.documentElement.lang === "ru";
    const up = russian ? "../../" : "../";

    const home = document.createElement("a");
    home.href = new URL(russian ? up + "ru/" : up, root).href;
    home.title = russian ? "Сайт CharPaper" : "CharPaper home";
    home.setAttribute("aria-label", home.title);
    home.innerHTML = '<img src="' + new URL(up + "icon.svg", root).href +
        '" width="20" height="20" alt="" style="vertical-align: middle">';

    const page = location.pathname.slice(root.pathname.length);
    const other = document.createElement("a");
    other.href = new URL((russian ? "../" : "ru/") + page, root).href;
    other.textContent = russian ? "EN" : "RU";
    other.title = russian ? "English" : "Русский";
    other.hreflang = russian ? "en" : "ru";
    other.style.fontWeight = "600";
    other.style.verticalAlign = "middle";

    buttons.prepend(home, other);
})();
