#include <Arduino.h>
#include "camera_service.h"
#include "printer_service.h"
#include "image_processor.h"
#include "settings_service.h"

const int BUTTON_PIN = 12; // Check your wiring
unsigned long lastDebounceTime = 0;
const unsigned long debounceDelay = 200;

SettingsService settingsService;

void applyCameraSettings()
{
  sensor_t *s = esp_camera_sensor_get();
  if (s)
  {
    AppSettings &cfg = settingsService.get();
    s->set_contrast(s, cfg.contrast);
    s->set_brightness(s, cfg.brightness);
    s->set_vflip(s, cfg.vFlip ? 1 : 0);
    s->set_hmirror(s, cfg.hMirror ? 1 : 0);
  }
}

void setup()
{
  Serial.begin(115200);
  Serial.println("Party Cam Starting...");

  pinMode(BUTTON_PIN, INPUT_PULLUP);

  CameraService::init();
  PrinterService::init();

  settingsService.begin();

  applyCameraSettings();

  Serial.println("System Ready.");
}

void loop()
{

  settingsService.handle();

  if (digitalRead(BUTTON_PIN) == LOW)
  {
    if ((millis() - lastDebounceTime) > debounceDelay)
    {
      Serial.println("[State] Capturing...");

      {
        auto frame = CameraService::capture();

        if (frame.isValid())
        {
          Serial.println("[State] Processing & Printing...");

          ImageProcessor::processAndPrint(frame, PrinterService::getInstance(), settingsService.get());
        }
        else
        {
          Serial.println("[Error] Capture Failed");
        }
      }

      Serial.println("[State] Ready.");
      lastDebounceTime = millis();
    }
  }
}
