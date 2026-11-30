// A way back to the landing page, beside the GitHub button.
(() => {
    const buttons = document.querySelector(".right-buttons");
    if (!buttons) return;
    const home = document.createElement("a");
    home.href = path_to_root + "../";
    home.title = "CharPaper home";
    home.setAttribute("aria-label", "CharPaper home");
    home.innerHTML = '<img src="' + path_to_root + '../icon.svg" width="20" height="20" alt="" style="vertical-align: middle">';
    buttons.prepend(home);
})();
