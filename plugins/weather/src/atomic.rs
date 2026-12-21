use crate::labels::WeatherLabel;
use crate::personalization::PersonalizationOverride;
use gtk4::Label;
use gtk4::prelude::*;
use smearor_model_widget::AtomicWidgetConfig;
use smearor_personalization_model::PersonalizationCommandMessage;
use smearor_personalization_model::PersonalizationStatusMessage;
use smearor_render_utils::resolve_codepoint;
use smearor_swipe_launcher_plugin_api::AtomicGraphicData;
use smearor_swipe_launcher_plugin_api::Color;
use smearor_swipe_launcher_plugin_api::FfiCoreContext;
use smearor_swipe_launcher_plugin_api::FfiEnvelopePayload;
use smearor_swipe_launcher_plugin_api::Locale;
use smearor_swipe_launcher_plugin_api::McpCapabilitiesRegistrator;
use smearor_swipe_launcher_plugin_api::MessageBroadcaster;
use smearor_swipe_launcher_plugin_api::MessageHandler;
use smearor_swipe_launcher_plugin_api::PluginConfig;
use smearor_swipe_launcher_plugin_api::PluginConstructionError;
use smearor_swipe_launcher_plugin_api::PluginConstructionErrorWrapper;
use smearor_swipe_launcher_plugin_api::PluginMeta;
use smearor_swipe_launcher_plugin_api::ViewData;
use smearor_swipe_launcher_plugin_api::WidgetIconRendering;
use smearor_swipe_launcher_plugin_api::apply_text_color;
use smearor_swipe_launcher_plugin_api::atomic_widget_impl;
use smearor_weather_model::DailyForecast;
use smearor_weather_model::TOPIC_STATUS;
use smearor_weather_model::WeatherCode;
use smearor_weather_model::WeatherCommandMessage;
use smearor_weather_model::WeatherStatusMessage;
use std::cell::RefCell;
use std::rc::Rc;
use std::str::FromStr;
use tracing::trace;

/// Which weather view an atomic widget renders.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AtomicView {
    /// Current conditions: icon + temperature + description.
    Current,
    /// Today's forecast: icon + max/min temps.
    ForecastToday,
    /// Tomorrow's forecast: icon + max/min temps.
    ForecastTomorrow,
    /// UV index.
    UvIndex,
    /// Sunrise time only.
    Sunrise,
    /// Sunset time only.
    Sunset,
    /// Cloud cover percentage and description.
    CloudCover,
    /// Sunshine duration for today.
    Sunshine,
    /// Precipitation probability for today.
    PrecipitationProbability,
    /// Precipitation amount sum for today.
    PrecipitationAmount,
    /// Current precipitation (rain, showers, snowfall).
    Precipitation,
    /// Wind speed and direction.
    Wind,
    /// Relative humidity.
    Humidity,
    /// Air quality index and pollutants.
    AirPollution,
    /// Atmospheric pressure.
    Pressure,
    /// Forecast strip — current conditions and the two daily forecasts
    /// as one `Stack` cell per span key (icon + temperature).
    ForecastGrid,
}

impl FromStr for AtomicView {
    type Err = String;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        match s {
            "weather_today" => Ok(Self::Current),
            "weather_forecast" => Ok(Self::ForecastToday),
            "weather_tomorrow" => Ok(Self::ForecastTomorrow),
            "weather_uv_index" => Ok(Self::UvIndex),
            "weather_sunrise" => Ok(Self::Sunrise),
            "weather_sunset" => Ok(Self::Sunset),
            "weather_cloud_cover" => Ok(Self::CloudCover),
            "weather_sunshine" => Ok(Self::Sunshine),
            "weather_precipitation_probability" => Ok(Self::PrecipitationProbability),
            "weather_precipitation_amount" => Ok(Self::PrecipitationAmount),
            "weather_precipitation" => Ok(Self::Precipitation),
            "weather_wind" => Ok(Self::Wind),
            "weather_humidity" => Ok(Self::Humidity),
            "weather_air_pollution" => Ok(Self::AirPollution),
            "weather_pressure" => Ok(Self::Pressure),
            "weather_forecast_grid" => Ok(Self::ForecastGrid),
            _ => Err(format!("Unknown weather atomic view: {s}")),
        }
    }
}

impl AtomicView {
    /// Renders this view's display data from the weather status and personalization override.
    pub fn render(&self, status: &WeatherStatusMessage, override_data: &PersonalizationOverride) -> ViewData {
        let locale = override_data.locale;
        if status.is_stale {
            let error = status.error_message.as_ref().map(|e| e.to_string()).unwrap_or_else(|| "Stale data".to_string());
            return ViewData::error("nf-weather-alien".to_string(), format!("Stale: {error}"));
        }
        if !status.success {
            let error = status.error_message.as_ref().map(|e| e.to_string()).unwrap_or_else(|| "No data".to_string());
            return ViewData::error("nf-weather-alien".to_string(), error);
        }
        match self {
            Self::Current => {
                let temp = status
                    .current
                    .temperature
                    .as_ref()
                    .copied()
                    .map(|t| override_data.format_temperature(t))
                    .unwrap_or_else(|| "--".to_string());
                let code = WeatherCode::from_code(status.current.weather_code.as_ref().copied().unwrap_or(999));
                let is_day = status.current.is_day.as_ref().copied().unwrap_or(true);
                let icon = code.icon_day_night(is_day).to_string();
                let desc = code.description().to_string();
                let color = status.current.temperature_level().and_then(|l| l.get_icon_color());
                ViewData::with_color(icon, temp, desc, color)
            }
            Self::ForecastToday => {
                let max = status
                    .daily
                    .today
                    .temperature_max
                    .as_ref()
                    .copied()
                    .map(|t| override_data.format_temperature_with_unit(t))
                    .unwrap_or_else(|| "--".to_string());
                let min = status
                    .daily
                    .today
                    .temperature_min
                    .as_ref()
                    .copied()
                    .map(|t| override_data.format_temperature_with_unit(t))
                    .unwrap_or_else(|| "--".to_string());
                let code = WeatherCode::from_code(status.daily.today.weather_code.as_ref().copied().unwrap_or(999));
                let icon = code.icon_day_night(true).to_string();
                let label = WeatherLabel::Today.localized_label(locale).to_string();
                ViewData::new(icon, format!("{max} / {min}"), label)
            }
            Self::ForecastTomorrow => {
                let max = status
                    .daily
                    .tomorrow
                    .temperature_max
                    .as_ref()
                    .copied()
                    .map(|t| override_data.format_temperature_with_unit(t))
                    .unwrap_or_else(|| "--".to_string());
                let min = status
                    .daily
                    .tomorrow
                    .temperature_min
                    .as_ref()
                    .copied()
                    .map(|t| override_data.format_temperature_with_unit(t))
                    .unwrap_or_else(|| "--".to_string());
                let code = WeatherCode::from_code(status.daily.tomorrow.weather_code.as_ref().copied().unwrap_or(999));
                let icon = code.icon_day_night(true).to_string();
                let label = WeatherLabel::Tomorrow.localized_label(locale).to_string();
                ViewData::new(icon, format!("{max} / {min}"), label)
            }
            Self::ForecastGrid => {
                let today = format_min_max(&status.daily.today, &override_data);
                let code = WeatherCode::from_code(status.daily.today.weather_code.as_ref().copied().unwrap_or(999));
                ViewData::new(code.icon_day_night(true).to_string(), today, WeatherLabel::Forecast.localized_label(locale).to_string())
            }
            Self::UvIndex => {
                let uv = status
                    .current
                    .uv_index
                    .as_ref()
                    .copied()
                    .map(|v| format!("{:.1}", v))
                    .unwrap_or_else(|| "--".to_string());
                let level = status.current.uv_index_level();
                let color = level.and_then(|l| l.get_icon_color());
                let icon = level.and_then(|l| l.get_icon_name()).unwrap_or_else(|| "nf-weather-day_sunny".to_string());
                let label = WeatherLabel::UvIndex.localized_label(locale).to_string();
                ViewData::with_color(icon, uv, label, color)
            }
            Self::Sunrise => {
                let sunrise = status
                    .daily
                    .today
                    .sunrise
                    .as_ref()
                    .map(|s| override_data.format_time(s))
                    .unwrap_or_else(|| "--:--".to_string());
                let label = WeatherLabel::Sunrise.localized_label(locale).to_string();
                ViewData::new("nf-weather-sunrise".to_string(), sunrise, label)
            }
            Self::Sunset => {
                let sunset = status
                    .daily
                    .today
                    .sunset
                    .as_ref()
                    .map(|s| override_data.format_time(s))
                    .unwrap_or_else(|| "--:--".to_string());
                let label = WeatherLabel::Sunset.localized_label(locale).to_string();
                ViewData::new("nf-weather-sunset".to_string(), sunset, label)
            }
            Self::CloudCover => {
                let cover = status
                    .current
                    .cloud_cover
                    .as_ref()
                    .copied()
                    .map(|c| format!("{:.0}%", c))
                    .unwrap_or_else(|| "--".to_string());
                let level = status.current.cloud_cover_level();
                let desc = level.map(|l| l.to_string()).unwrap_or_default();
                let icon = level.and_then(|l| l.get_icon_name()).unwrap_or_else(|| "nf-weather-cloudy".to_string());
                ViewData::new(icon, cover, desc)
            }
            Self::Sunshine => {
                let hours = status
                    .daily
                    .today
                    .sunshine_duration
                    .as_ref()
                    .copied()
                    .map(|s| format!("{:.1}h", s / 3600.0))
                    .unwrap_or_else(|| "--".to_string());
                let level = status.daily.today.sunshine_level();
                let label = WeatherLabel::Sunshine.localized_label(locale);
                let desc = level.as_ref().map(|l| l.to_string()).unwrap_or_else(|| label.to_string());
                let color = level.as_ref().and_then(|l| l.get_icon_color());
                let icon = level.and_then(|l| l.get_icon_name()).unwrap_or_else(|| "nf-weather-day-sunny".to_string());
                ViewData::with_color(icon, hours, desc, color)
            }
            Self::PrecipitationProbability => {
                let prob = status
                    .daily
                    .today
                    .precipitation_probability_max
                    .as_ref()
                    .copied()
                    .map(|p| format!("{:.0}%", p))
                    .unwrap_or_else(|| "--".to_string());
                let level = status.daily.today.precipitation_probability_level();
                let label = WeatherLabel::RainChance.localized_label(locale);
                let desc = level.map(|l| l.to_string()).unwrap_or_else(|| label.to_string());
                let color = level.and_then(|l| l.get_icon_color());
                let icon = level.and_then(|l| l.get_icon_name()).unwrap_or_else(|| "nf-weather-rain-mix".to_string());
                ViewData::with_color(icon, prob, desc, color)
            }
            Self::PrecipitationAmount => {
                let sum = status
                    .daily
                    .today
                    .precipitation_sum
                    .as_ref()
                    .copied()
                    .map(|s| override_data.format_precipitation(s))
                    .unwrap_or_else(|| "--".to_string());
                let level = status.daily.today.precipitation_amount_level();
                let label = WeatherLabel::RainAmount.localized_label(locale);
                let desc = level.map(|l| l.to_string()).unwrap_or_else(|| label.to_string());
                let color = level.and_then(|l| l.get_icon_color());
                let icon = level.and_then(|l| l.get_icon_name()).unwrap_or_else(|| "nf-weather-rain".to_string());
                ViewData::with_color(icon, sum, desc, color)
            }
            Self::Precipitation => {
                let precip = status
                    .current
                    .precipitation
                    .as_ref()
                    .copied()
                    .map(|p| override_data.format_precipitation(p))
                    .unwrap_or_else(|| "--".to_string());
                let level = status.current.precipitation_intensity();
                let label = WeatherLabel::Precipitation.localized_label(locale);
                let desc = level.map(|l| l.to_string()).unwrap_or_else(|| label.to_string());
                let icon = level.and_then(|l| l.get_icon_name()).unwrap_or_else(|| "nf-weather-rain".to_string());
                ViewData::new(icon, precip, desc)
            }
            Self::Wind => {
                let speed = status
                    .current
                    .wind_speed
                    .as_ref()
                    .copied()
                    .map(|s| override_data.format_wind_speed(s))
                    .unwrap_or_else(|| "--".to_string());
                let dir = status.current.wind_direction().map(|d| d.abbreviation().to_string()).unwrap_or_default();
                let wind_dir = status.current.wind_direction();
                let icon = wind_dir.and_then(|d| d.get_icon_name()).unwrap_or_else(|| "nf-weather-windy".to_string());
                let color = status.current.wind_speed_level().and_then(|l| l.get_icon_color());
                ViewData::with_color(icon, speed, dir, color)
            }
            Self::Humidity => {
                let humidity = status
                    .current
                    .relative_humidity
                    .as_ref()
                    .copied()
                    .map(|h| format!("{:.0}%", h))
                    .unwrap_or_else(|| "--".to_string());
                let level = status.current.humidity_level();
                let color = level.and_then(|l| l.get_icon_color());
                let icon = level.and_then(|l| l.get_icon_name()).unwrap_or_else(|| "nf-weather-humidity".to_string());
                let label = WeatherLabel::Humidity.localized_label(locale).to_string();
                ViewData::with_color(icon, humidity, label, color)
            }
            Self::AirPollution => {
                if let Some(aq) = status.air_quality.as_ref() {
                    let aqi = aq
                        .european_aqi
                        .as_ref()
                        .copied()
                        .map(|v| format!("{:.0}", v))
                        .unwrap_or_else(|| "--".to_string());
                    let pm = aq.pm2_5.as_ref().copied().map(|v| format!("PM2.5: {:.1}", v)).unwrap_or_default();
                    let level = aq.air_quality_level();
                    let color = level.and_then(|l| l.get_icon_color());
                    let icon = level.and_then(|l| l.get_icon_name()).unwrap_or_else(|| "nf-weather-smog".to_string());
                    ViewData::with_color(icon, format!("AQI: {aqi}"), pm, color)
                } else {
                    ViewData::new("nf-weather-smog".to_string(), "--".to_string(), "N/A".to_string())
                }
            }
            Self::Pressure => {
                let pressure = status
                    .current
                    .pressure
                    .as_ref()
                    .copied()
                    .map(|p| override_data.format_pressure(p))
                    .unwrap_or_else(|| "--".to_string());
                let level = status.current.pressure_level();
                let color = level.and_then(|l| l.get_icon_color());
                let icon = level.and_then(|l| l.get_icon_name()).unwrap_or_else(|| "nf-weather-barometer".to_string());
                let label = WeatherLabel::Pressure.localized_label(locale).to_string();
                ViewData::with_color(icon, pressure, label, color)
            }
        }
    }
}

/// Atomic weather widget that renders a single weather view.
///
/// Subscribes to `service.weather.state` and renders only the view specified
/// at construction time. No view switching — each atomic widget is a
/// single-purpose display.
pub struct WeatherAtomicWidget {
    pub meta: PluginMeta,
    pub core_context: Option<FfiCoreContext>,
    pub config: AtomicWidgetConfig,
    pub view: AtomicView,
    pub icon_label: Rc<RefCell<Option<Label>>>,
    pub main_label: Rc<RefCell<Option<Label>>>,
    pub info_label: Rc<RefCell<Option<Label>>>,
    pub latest_status: Rc<RefCell<Option<WeatherStatusMessage>>>,
    pub personalization: Rc<RefCell<PersonalizationOverride>>,
}

impl WeatherAtomicWidget {
    pub(crate) fn new(config: PluginConfig, core_context: Option<FfiCoreContext>) -> Result<Self, PluginConstructionErrorWrapper> {
        let widget_config: AtomicWidgetConfig = serde_json::from_value(config.config.clone())
            .map_err(|error| PluginConstructionErrorWrapper::new(PluginConstructionError::FailedToParseWidgetConfig, error.to_string().into()))?;

        let widget_name = config.config.get("widget").and_then(|v| v.as_str()).unwrap_or_default();

        let view = AtomicView::from_str(widget_name).unwrap_or(AtomicView::Current);

        let widget = WeatherAtomicWidget {
            meta: PluginMeta::try_from(&config)?,
            core_context,
            config: widget_config,
            view,
            icon_label: Rc::new(RefCell::new(None)),
            main_label: Rc::new(RefCell::new(None)),
            info_label: Rc::new(RefCell::new(None)),
            latest_status: Rc::new(RefCell::new(None)),
            personalization: Rc::new(RefCell::new(PersonalizationOverride::default())),
        };
        widget.register_mcp_capabilities();
        widget.request_initial_status();
        widget.request_personalization_status();
        Ok(widget)
    }

    fn request_personalization_status(&self) {
        MessageBroadcaster::get_broadcaster(self).broadcast_message_to_topic(PersonalizationCommandMessage::request_status());
    }

    fn update_ui(&self, status: &WeatherStatusMessage) {
        let override_data = self.personalization.borrow().clone();
        let view_data = self.view.render(status, &override_data).with_text_colors(&self.config.text_colors);
        let icon_char = resolve_codepoint(&view_data.icon_name).unwrap_or('\u{f07b}');
        smearor_swipe_launcher_plugin_api::update_labels(
            &*self.icon_label.borrow(),
            &*self.main_label.borrow(),
            &*self.info_label.borrow(),
            &icon_char.to_string(),
            &view_data.main_text,
            &view_data.info_text,
        );
        apply_atomic_icon_color(&self.icon_label, view_data.icon_color);
        if let Some(ref label) = *self.main_label.borrow() {
            apply_text_color(label, view_data.main_text_color);
        }
        if let Some(ref label) = *self.info_label.borrow() {
            apply_text_color(label, view_data.info_text_color);
        }
    }

    /// Extract graphic rendering data from the latest status.
    ///
    /// Returns `(icon_char, main_text, info_text, is_error)` for the
    /// centralised rendering pipeline.
    fn render_atomic_graphic_data(&self) -> AtomicGraphicData {
        let status = self.latest_status.borrow();
        let Some(status) = status.as_ref() else {
            return AtomicGraphicData::error('\u{f07b}', "Loading...".to_string());
        };

        if status.is_stale {
            let error = status.error_message.as_ref().map(|e| e.to_string()).unwrap_or_else(|| "Stale data".to_string());
            return AtomicGraphicData::error('\u{f07b}', format!("Stale: {error}"));
        }

        if !status.success {
            let error = status.error_message.as_ref().map(|e| e.to_string()).unwrap_or_else(|| "No data".to_string());
            return AtomicGraphicData::error('\u{f07b}', error);
        }

        let override_data = self.personalization.borrow().clone();
        let view_data = self.view.render(status, &override_data).with_text_colors(&self.config.text_colors);
        let icon_char = resolve_codepoint(&view_data.icon_name).unwrap_or('\u{f07b}');
        let mut data = AtomicGraphicData::new(icon_char, view_data.main_text, view_data.info_text);
        data.is_error = view_data.is_error;
        data.icon_color = view_data.icon_color.map(|c| c.to_rgba());
        data.main_text_color = view_data.main_text_color.map(|c| c.to_rgba());
        data.info_text_color = view_data.info_text_color.map(|c| c.to_rgba());
        data
    }
}

/// All CSS classes that can be applied for icon coloring.
const ICON_COLOR_CLASSES: &[&str] = &[
    "icon-color-green",
    "icon-color-light-green",
    "icon-color-yellow",
    "icon-color-orange",
    "icon-color-red",
    "icon-color-dark-red",
    "icon-color-dark-blue",
    "icon-color-blue",
    "icon-color-light-blue",
    "icon-color-black",
    "icon-color-white",
    "icon-color-default",
];

/// Removes all icon color CSS classes, then applies the one for `color` if present.
fn apply_atomic_icon_color(icon_label: &Rc<RefCell<Option<Label>>>, color: Option<Color>) {
    if let Some(ref label) = *icon_label.borrow() {
        for class in ICON_COLOR_CLASSES {
            label.remove_css_class(class);
        }
        if let Some(c) = color {
            label.add_css_class(c.css_class());
        }
    }
}

atomic_widget_impl! {
    widget: WeatherAtomicWidget,
    status: WeatherStatusMessage,
    topic: TOPIC_STATUS,
    debug_tag: "weather-atomic",
    mcp_description: "Weather atomic widget",
    css_prefix: "weather",
    default_icon: '\u{f07b}',
    default_main: "--",
    default_info: "Loading...",
    refresh_command: WeatherCommandMessage::refresh(),
    graphic_renderer: true,
    extra_message_types: [FfiEnvelopePayload<PersonalizationStatusMessage>]
}

/// Formats a daily forecast's max/min as `"24°/16°C"` — the leading
/// temperature drops its unit letter to keep the cell text short.
fn format_min_max(day: &DailyForecast, override_data: &PersonalizationOverride) -> String {
    let max = day
        .temperature_max
        .as_ref()
        .copied()
        .map(|t| override_data.format_temperature_with_unit(t).trim_end_matches(['C', 'F']).to_string());
    let min = day.temperature_min.as_ref().copied().map(|t| override_data.format_temperature_with_unit(t));
    match (max, min) {
        (Some(max), Some(min)) => format!("{max}/{min}"),
        (Some(max), None) => max,
        (None, Some(min)) => min,
        (None, None) => "--".to_string(),
    }
}

impl smearor_swipe_launcher_plugin_api::AtomicGraphicRenderer for WeatherAtomicWidget {
    /// Renders the `ForecastGrid` view — current conditions plus the two
    /// daily forecasts as `Stack` cells aligned to the span's key grid,
    /// one cell per key. Other views return `false` and fall back to the
    /// default icon+text pipeline.
    fn render_graphic(&self, pixels: &mut [u8], width: u32, height: u32) -> bool {
        use smearor_commons_drawing::DrawIndicatorOps;
        use smearor_commons_drawing::TileCell;
        use smearor_commons_drawing::TileGrid;
        use smearor_commons_drawing::TileIcon;
        use smearor_commons_drawing::TileText;
        use smearor_commons_geometry::Pixels;
        use smearor_commons_geometry::Rect;
        use smearor_commons_geometry::Vec2;
        use smearor_render_utils::COLOR_TEXT_ACTIVE;
        use smearor_render_utils::draw_specs;
        use smearor_render_utils::label_font;
        use smearor_render_utils::nerd_font;
        use smearor_render_utils::spec_color;
        use smearor_render_utils::text_color;

        if self.view != AtomicView::ForecastGrid {
            return false;
        }
        let status = self.latest_status.borrow();
        let Some(status) = status.as_ref() else { return false };
        if !status.success || status.is_stale {
            return false;
        }

        let override_data = self.personalization.borrow().clone();
        let current_code = WeatherCode::from_code(status.current.weather_code.as_ref().copied().unwrap_or(999));
        let current_icon = current_code.icon_day_night(status.current.is_day.as_ref().copied().unwrap_or(true)).to_string();
        let current_temp = status
            .current
            .temperature
            .as_ref()
            .copied()
            .map(|t| override_data.format_temperature_with_unit(t))
            .unwrap_or_else(|| "--".to_string());
        let cells_content = [
            (current_icon, current_temp),
            (
                WeatherCode::from_code(status.daily.today.weather_code.as_ref().copied().unwrap_or(999))
                    .icon_day_night(true)
                    .to_string(),
                format_min_max(&status.daily.today, &override_data),
            ),
            (
                WeatherCode::from_code(status.daily.tomorrow.weather_code.as_ref().copied().unwrap_or(999))
                    .icon_day_night(true)
                    .to_string(),
                format_min_max(&status.daily.tomorrow, &override_data),
            ),
        ];

        smearor_render_utils::fill_background(pixels, width, height, smearor_render_utils::background_color(false));
        draw_specs(pixels, width, height, |target| {
            let text_col = spec_color(text_color(false));
            let accent = spec_color(COLOR_TEXT_ACTIVE);
            let cells: Vec<TileCell> = cells_content
                .iter()
                .enumerate()
                .map(|(i, (icon_name, text))| {
                    let icon_char = resolve_codepoint(icon_name).unwrap_or('\u{f07b}');
                    // The current-conditions cell anchors "now" — accent its icon.
                    let icon_col = if i == 0 { accent } else { text_col };
                    TileCell::Stack {
                        icon: TileIcon::new(icon_char)
                            .with_font(nerd_font().expect("nerd font embedded"))
                            .with_color(icon_col),
                        text: TileText::new(text.as_str(), text_col).with_font(label_font().expect("label font embedded")),
                    }
                })
                .collect();
            let bounds = Rect::new(Vec2::<Pixels>::default(), Vec2::<Pixels>::new(f64::from(width), f64::from(height)));
            let layout = self.config.span.grid_for(cells.len() as u32);
            let grid = TileGrid::new(bounds, layout.cell_grid()).with_cells(&cells);
            let _ = target.draw_tile_grid(grid);
        });
        true
    }
}

impl MessageHandler<FfiEnvelopePayload<PersonalizationStatusMessage>> for WeatherAtomicWidget {
    fn handle_message(&self, message: FfiEnvelopePayload<PersonalizationStatusMessage>, _sender_id: &str) {
        trace!("weather atomic widget: received personalization status");
        let status = message.0;
        let locale = status.locale.as_ref().map(|l| Locale::from_str(l).unwrap_or_default()).unwrap_or_default();
        let override_data = PersonalizationOverride {
            temperature_unit: Some(status.temperature_unit),
            wind_speed_unit: Some(status.wind_speed_unit),
            measurement_system: Some(status.measurement_system),
            time_format: Some(status.time_format),
            locale,
        };
        *self.personalization.borrow_mut() = override_data;
        if let Some(ref status) = *self.latest_status.borrow() {
            self.update_ui(status);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use smearor_swipe_launcher_plugin_api::GraphicRenderer;
    use smearor_weather_model::CurrentWeather;
    use smearor_weather_model::DailyForecast;
    use smearor_weather_model::DailyForecastData;

    /// Dumps the `ForecastGrid` span — `span_cols=3` at 216x72 lays the
    /// current / today / tomorrow cells out one `Stack` cell per key:
    /// weather icon over its temperature text, the current cell's icon
    /// accented. Rendered under `render_mode = "graphic_only"`.
    /// `cargo test -p smearor-weather-widget dump_forecast_grid -- --ignored`
    /// writes /tmp/weather_forecast_grid.png.
    #[test]
    #[ignore]
    fn dump_forecast_grid() {
        let config = PluginConfig::from_str(
            r#"{"widget":"weather_forecast_grid","render_mode":"graphic_only","span_group":"forecast","span_index":0,"span_rows":1,"span_cols":3}"#,
        )
        .unwrap();
        let widget = WeatherAtomicWidget::new(config, None).unwrap();

        let day = |code: u16, max: f32, min: f32| DailyForecast {
            weather_code: stabby::option::Option::Some(code),
            temperature_max: stabby::option::Option::Some(max),
            temperature_min: stabby::option::Option::Some(min),
            ..Default::default()
        };
        let mut status = WeatherStatusMessage::new(52.5, 13.4);
        status.success = true;
        status.current = CurrentWeather {
            temperature: stabby::option::Option::Some(12.0),
            weather_code: stabby::option::Option::Some(3),
            is_day: stabby::option::Option::Some(true),
            ..Default::default()
        };
        status.daily = DailyForecastData {
            today: day(61, 15.0, 8.0),
            tomorrow: day(0, 19.0, 9.0),
        };
        *widget.latest_status.borrow_mut() = Some(status);

        let layout = widget.config.span.grid_for(3);
        assert_eq!(layout.cell_grid(), smearor_commons_geometry::Grid::new(3, 1));
        let graphic = GraphicRenderer::render_graphic(&widget, 216, 72);
        let img: image::RgbaImage = image::ImageBuffer::from_raw(graphic.width, graphic.height, graphic.as_pixels().to_vec()).unwrap();
        img.save("/tmp/weather_forecast_grid.png").unwrap();
    }
}

#[cfg(test)]
mod dbg_tests {
    use super::*;

    #[test]
    fn probe_format() {
        let day = DailyForecast {
            temperature_max: stabby::option::Option::Some(19.0),
            temperature_min: stabby::option::Option::Some(9.0),
            ..Default::default()
        };
        let o = PersonalizationOverride::default();
        println!("min_max='{}'", format_min_max(&day, &o));
        println!("unit='{}'", o.format_temperature_with_unit(12.0));
    }
}
