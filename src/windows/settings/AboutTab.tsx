import { useEffect, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import type { AppInfo } from "../../types";
import { t } from "../../i18n";
import { translateError } from "../../errors";
import { Icon } from "../../components/ui";
import appIcon from "../../assets/app-icon.png";

export default function AboutTab() {
  const [info, setInfo] = useState<AppInfo | null>(null);
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    invoke<AppInfo>("get_app_info")
      .then(setInfo)
      .catch((e) => setError(translateError(e)));
  }, []);

  const openFolder = async (command: "open_data_dir" | "open_log_dir") => {
    setError(null);
    try {
      await invoke(command);
    } catch (e) {
      setError(translateError(e));
    }
  };

  return (
    <section className="tab">
      <header className="tab__header">
        <h2 className="tab__title">{t("aboutTitle")}</h2>
        <p className="tab__subtitle">{t("aboutTagline")}</p>
      </header>

      {error && (
        <div className="notice notice--error">
          <Icon name="alert" size={15} />
          <span>{error}</span>
        </div>
      )}

      <div className="card about-hero">
        <img className="about-logo" src={appIcon} alt="" />
        <div className="about-hero__text">
          <div className="about-name">{t("aboutProductName")}</div>
          <div className="about-chips">
            <span className="chip">Rust</span>
            <span className="chip">Tauri 2</span>
            <span className="chip">React</span>
            <span className="chip">WebView2</span>
            {info && <span className="chip chip--accent">v{info.version}</span>}
          </div>
        </div>
      </div>

      {info && (
        <div className="card">
          <div className="setting-row">
            <span className="setting-row__tile">
              <Icon name="info" size={18} />
            </span>
            <div className="setting-row__text">
              <div className="setting-row__title">{t("aboutVersion")}</div>
            </div>
            <div className="setting-row__control about-value">{info.version}</div>
          </div>
          <div className="setting-row">
            <span className="setting-row__tile">
              <Icon name="folder" size={18} />
            </span>
            <div className="setting-row__text">
              <div className="setting-row__title">{t("aboutDataDir")}</div>
              <code className="about-path">{info.data_dir}</code>
            </div>
            <div className="setting-row__control">
              <button
                type="button"
                className="btn btn--small"
                onClick={() => void openFolder("open_data_dir")}
              >
                <Icon name="folder" size={14} />
                <span>{t("openDataDir")}</span>
              </button>
            </div>
          </div>
          <div className="setting-row">
            <span className="setting-row__tile">
              <Icon name="file" size={18} />
            </span>
            <div className="setting-row__text">
              <div className="setting-row__title">{t("aboutLogDir")}</div>
              <code className="about-path">{info.log_dir}</code>
            </div>
            <div className="setting-row__control">
              <button
                type="button"
                className="btn btn--small"
                onClick={() => void openFolder("open_log_dir")}
              >
                <Icon name="folder" size={14} />
                <span>{t("openLogDir")}</span>
              </button>
            </div>
          </div>
        </div>
      )}
    </section>
  );
}
