/* What generated code needs of the mathematics library, for compilers without a
   C library for their target. Only the tests use this file. */

#ifndef FREESTANDING_MATH_H
#define FREESTANDING_MATH_H

#define INFINITY (__builtin_inff())
#define NAN (__builtin_nanf(""))

#define ONE_ARGUMENT(name) \
    double name(double a); \
    float name##f(float a);
#define TWO_ARGUMENTS(name) \
    double name(double a, double b); \
    float name##f(float a, float b);

ONE_ARGUMENT(fabs)
ONE_ARGUMENT(floor)
ONE_ARGUMENT(ceil)
ONE_ARGUMENT(round)
ONE_ARGUMENT(trunc)
ONE_ARGUMENT(sqrt)
ONE_ARGUMENT(exp)
ONE_ARGUMENT(log)
ONE_ARGUMENT(log10)
ONE_ARGUMENT(sin)
ONE_ARGUMENT(cos)
ONE_ARGUMENT(tan)
ONE_ARGUMENT(asin)
ONE_ARGUMENT(acos)
ONE_ARGUMENT(atan)
ONE_ARGUMENT(sinh)
ONE_ARGUMENT(cosh)
ONE_ARGUMENT(tanh)
ONE_ARGUMENT(asinh)
ONE_ARGUMENT(acosh)
ONE_ARGUMENT(atanh)
ONE_ARGUMENT(erf)
ONE_ARGUMENT(erfc)
TWO_ARGUMENTS(pow)
TWO_ARGUMENTS(atan2)
TWO_ARGUMENTS(fmod)

#endif
