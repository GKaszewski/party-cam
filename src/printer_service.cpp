#include "printer_service.h"

PrinterService *PrinterService::instance = nullptr;

PrinterService::PrinterService()
{
    printerSerial = new HardwareSerial(1); // replace it with not a magic number
    printer = new Adafruit_Thermal(printerSerial, Config::PIN_PRINTER_RX);
}

void PrinterService::init()
{
    if (instance == nullptr)
    {
        instance = new PrinterService();
    }

    instance->printerSerial->begin(Config::BAUD_RATE, SERIAL_8N1, Config::PIN_PRINTER_RX, Config::PIN_PRINTER_TX);
    instance->printer->begin();
}

PrinterService &PrinterService::getInstance()
{
    if (!instance)
        init();
    return *instance;
}

void PrinterService::wake()
{
    printer->wake();
}

void PrinterService::sleep()
{
    printer->sleep();
}

void PrinterService::feed(int lines)
{
    printer->feed(lines);
}

void PrinterService::printBitmap(int w, int h, const uint8_t *bitmap)
{
    printer->printBitmap(w, h, bitmap);
}

void PrinterService::printText(const String &text)
{
    printer->println(text);
}

void PrinterService::setHeat(uint8_t heatTime)
{
    constexpr int heatDots = 11;
    constexpr int heatInterval = 50;

    printer->setHeatConfig(heatDots, heatTime, heatInterval);
}